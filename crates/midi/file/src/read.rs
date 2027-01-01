use super::*;

#[derive(Debug, Clone, Copy)]
struct Cursor<'a> {
    bytes: &'a [u8],
    pos: usize,
}
impl<'a> Cursor<'a> {
    fn take(&mut self, p: Place, n: usize) -> Result<&'a [u8], Error> {
        let Some((head, tail)) = self.bytes.split_at_checked(n) else {
            let declared = n as u64;
            let available = self.bytes.len() as u64;
            let fault =
                if p.event.is_some() { Malformed::TrackOverrun { declared, available } } else { Malformed::Truncated { declared, available } };
            return Err(p.bad(self.pos + self.bytes.len(), fault));
        };
        self.bytes = tail;
        self.pos += n;
        Ok(head)
    }
    fn byte(&mut self, p: Place) -> Result<u8, Error> {
        Ok(self.take(p, 1)?[0])
    }
    fn vlq(&mut self, p: Place, padded: &mut bool) -> Result<u32, Error> {
        let start = self.pos;
        let mut v = 0;
        for i in 0..4 {
            let b = self.byte(p)?;
            v = (v << 7) | u32::from(b & 127);
            if b < 128 {
                if i != 0 && v < 128 {
                    return Err(p.bad(start, Malformed::PaddedSmallVlq));
                }
                *padded |= v < (1 << (7 * i)) && i != 0;
                return Ok(v);
            }
        }
        Err(p.bad(self.pos - 1, Malformed::VlqTooLong))
    }
    fn chunk(&mut self, p: Place) -> Result<Chunk<'a>, Error> {
        let offset = self.pos;
        let id = self.take(p, 4)?;
        let id = [id[0], id[1], id[2], id[3]];
        if &id == b"MThd" && offset != 0 {
            return Err(p.bad(offset, Malformed::RepeatedHeader));
        }
        let size = self.take(p, 4)?;
        let n = u32::from_be_bytes([size[0], size[1], size[2], size[3]]) as usize;
        let payload = self.take(p, n)?;
        Ok(Chunk { ordinal: p.chunk.unwrap_or_default(), offset, id, payload })
    }
}

/// Complete chunk, including header and unrecognized chunks. Offset points to the ID.
#[derive(Debug, Clone, Copy)]
pub struct Chunk<'a> {
    pub ordinal: usize,
    pub offset: usize,
    pub id: [u8; 4],
    pub payload: &'a [u8],
}

/// Physical chunk iterator, beginning with MThd.
#[derive(Clone)]
pub struct Chunks<'a> {
    cursor: Cursor<'a>,
    ordinal: usize,
}
impl<'a> Iterator for Chunks<'a> {
    type Item = Chunk<'a>;
    fn next(&mut self) -> Option<Self::Item> {
        if self.cursor.bytes.is_empty() {
            return None;
        }
        let chunk = self.cursor.chunk(Place { chunk: Some(self.ordinal), ..Place::default() }).ok()?;
        self.ordinal += 1;
        Some(chunk)
    }
}

/// Fully validated file. The original input remains borrowed for replay.
#[derive(Debug, Clone, Copy)]
pub struct File<'a> {
    bytes: &'a [u8],
    format: u16,
    division: u16,
    count: usize,
    total: usize,
    extension: &'a [u8],
}
impl<'a> File<'a> {
    /// Validate every chunk and event. On failure no valid prefix is returned.
    pub fn parse(bytes: &'a [u8], limits: Limits) -> Result<Self, Error> {
        let mut p = Place::default();
        p.check(0, Resource::InputBytes, bytes.len() as u64, limits.input_bytes as u64)?;
        p.chunk = Some(0);
        if !bytes.starts_with(b"MThd") {
            return Err(p.bad(0, Malformed::NotMidiFile));
        }
        let mut c = Cursor { bytes, pos: 0 };
        let b = c.chunk(p)?.payload;
        if b.len() < 6 {
            return Err(p.bad(4, Malformed::ShortHeader(b.len() as u32)));
        }
        p.check(0, Resource::Chunks, 1, limits.chunks as u64)?;
        let format = u16::from_be_bytes([b[0], b[1]]);
        let count = usize::from(u16::from_be_bytes([b[2], b[3]]));
        let division = u16::from_be_bytes([b[4], b[5]]);
        header(format, count, division, limits)?;
        let mut found = 0;
        let mut ordinal = 1;
        let mut total = 0;
        while !c.bytes.is_empty() {
            p.chunk = Some(ordinal);
            let is_track = c.bytes.starts_with(b"MTrk");
            p.track = is_track.then_some(found);
            let chunk = c.chunk(p)?;
            ordinal += 1;
            p.check(chunk.offset, Resource::Chunks, ordinal as u64, limits.chunks as u64)?;
            if is_track {
                if found >= count {
                    return Err(p.bad(chunk.offset, Malformed::TrackCount { declared: count, found: found + 1 }));
                }
                p.check(chunk.offset + 4, Resource::TrackBytes, chunk.payload.len() as u64, limits.track_bytes as u64)?;
                let mut events = Track { chunk, index: found }.events();
                while events.step(total, limits)?.is_some() {
                    total += 1;
                }
                found += 1;
            }
        }
        if found != count {
            p.chunk = Some(ordinal);
            p.track = Some(found);
            return Err(p.bad(c.pos, Malformed::TrackCount { declared: count, found }));
        }
        Ok(Self { bytes, format, division, count, total, extension: &b[6..] })
    }
    /// Format word from MThd.
    pub fn format(self) -> u16 {
        self.format
    }
    /// Ticks per quarter note.
    pub fn division(self) -> u16 {
        self.division
    }
    /// Declared and verified number of tracks.
    pub fn track_count(self) -> usize {
        self.count
    }
    /// Number of events across all tracks, including every end.
    pub fn event_count(self) -> usize {
        self.total
    }
    /// Bytes following the six required header bytes, starting at offset 14.
    pub fn header_extension(self) -> &'a [u8] {
        self.extension
    }
    /// All chunks in source order.
    pub fn chunks(self) -> Chunks<'a> {
        Chunks { cursor: Cursor { bytes: self.bytes, pos: 0 }, ordinal: 0 }
    }
    /// Tracks in physical order, skipping other chunks.
    /// Each call scans from the start. Use one iterator for all tracks.
    /// Repeatedly calling `tracks().nth(k)` can take quadratic time.
    pub fn tracks(self) -> impl Iterator<Item = Track<'a>> + Clone {
        self.chunks().filter(|c| &c.id == b"MTrk").enumerate().map(|(index, chunk)| Track { index, chunk })
    }
}

/// A validated track.
#[derive(Debug, Clone, Copy)]
pub struct Track<'a> {
    chunk: Chunk<'a>,
    index: usize,
}
impl<'a> Track<'a> {
    /// Zero-based track index.
    pub fn ordinal(self) -> usize {
        self.index
    }
    /// Source chunk including raw event bytes.
    pub fn chunk(self) -> Chunk<'a> {
        self.chunk
    }
    /// Replay the track from tick zero.
    pub fn events(self) -> Events<'a> {
        Events {
            cursor: Cursor { bytes: self.chunk.payload, pos: self.chunk.offset + 8 },
            state: State::default(),
            track: self.index,
            chunk: self.chunk.ordinal,
            ordinal: 0,
        }
    }
}

/// Infallible event replay over validated bytes.
#[derive(Clone)]
pub struct Events<'a> {
    cursor: Cursor<'a>,
    state: State,
    track: usize,
    chunk: usize,
    ordinal: usize,
}
impl<'a> Iterator for Events<'a> {
    type Item = LocatedEvent<'a>;
    fn next(&mut self) -> Option<Self::Item> {
        self.step(0, Limits::UNLIMITED).ok().flatten()
    }
}
impl<'a> Events<'a> {
    fn step(&mut self, total: usize, limits: Limits) -> Result<Option<LocatedEvent<'a>>, Error> {
        use Malformed::*;
        let c = &mut self.cursor;
        let s = &mut self.state;
        let offset = c.pos;
        let mut p = Place { track: Some(self.track), chunk: Some(self.chunk), event: Some(self.ordinal), tick: Some(s.tick) };
        if c.bytes.is_empty() {
            s.require_closed()?;
            if !s.ended {
                return Err(p.bad(offset, MissingEnd));
            }
            return Ok(None);
        }
        if s.ended {
            return Err(p.bad(offset, AfterEnd));
        }
        p.check(offset, Resource::Events, total as u64 + 1, limits.events as u64)?;
        let mut nonminimal = false;
        let delta = c.vlq(p, &mut nonminimal)?;
        s.advance(&mut p, offset, delta, limits)?;
        let at = c.pos;
        let status = if c.bytes.first().is_some_and(|&b| b < 128) { s.running.ok_or_else(|| p.bad(at, MissingStatus))? } else { c.byte(p)? };
        s.status(p, at, status)?;
        let kind = match status {
            0x80..=0xef => {
                let mut data = || {
                    let b = c.byte(p)?;
                    if b > 127 { Err(p.bad(c.pos - 1, Data(b))) } else { Ok(b) }
                };
                let a = data()?;
                use Message::*;
                let message = match status >> 4 {
                    8 => NoteOff { key: a, velocity: data()? },
                    9 => NoteOn { key: a, velocity: data()? },
                    10 => PolyPressure { key: a, pressure: data()? },
                    11 => ControlChange { controller: a, value: data()? },
                    12 => ProgramChange(a),
                    13 => ChannelPressure(a),
                    _ => PitchBend(u16::from(a) | (u16::from(data()?) << 7)),
                };
                Kind::Channel { channel: status & 15, message }
            }
            0xff | 0xf0 | 0xf7 => {
                let ty = if status == 0xff {
                    let v = c.byte(p)?;
                    s.meta_type(p, c.pos - 1, v)?;
                    Some(v)
                } else {
                    None
                };
                let len_at = c.pos;
                let len = c.vlq(p, &mut nonminimal)? as usize;
                let start = c.pos;
                let payload = c.take(p, len)?;
                p.check(len_at, Resource::PayloadBytes, len as u64, limits.payload_bytes as u64)?;
                if let Some(ty) = ty {
                    s.fields(p, start, ty, payload)?;
                    Kind::Meta { ty, payload }
                } else {
                    let open = s.opening.is_some();
                    s.packet(p, start, payload)?;
                    if status == 0xf0 {
                        Kind::Start(payload)
                    } else if open {
                        Kind::Continue(payload)
                    } else {
                        Kind::Escape(payload)
                    }
                }
            }
            _ => return Err(p.bad(at, Status(status))),
        };
        let ordinal = self.ordinal;
        self.ordinal += 1;
        Ok(Some(LocatedEvent { track: self.track, ordinal, offset, delta, tick: s.tick, kind, nonminimal }))
    }
}
