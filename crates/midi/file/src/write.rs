use super::*;

/// Exact canonical size, including a zero-delta end for each track without one.
/// Both input and output byte limits apply to the encoded result.
pub fn encoded_len(format: u16, division: u16, tracks: &[&[Event<'_>]], limits: Limits) -> Result<usize, Error> {
    encode(format, division, tracks.len(), tracks.iter().map(|t| t.iter().copied()), limits, None)
}

/// Write canonical bytes and return the number used. No destination bytes
/// change on failure. Existing ends (including their extensions) are retained.
pub fn write(format: u16, division: u16, tracks: &[&[Event<'_>]], limits: Limits, out: &mut [u8]) -> Result<usize, Error> {
    encode(format, division, tracks.len(), tracks.iter().map(|t| t.iter().copied()), limits, Some(out))
}

impl File<'_> {
    /// Size after dropping header surplus and unknown chunks and normalizing
    /// VLQs and running status. Both byte limits apply to the result.
    pub fn encoded_len(self, limits: Limits) -> Result<usize, Error> {
        self.encode_file(limits, None)
    }
    /// Encode the validated tracks in their original order. Failure leaves
    /// the entire destination unchanged. Returns the number of bytes used.
    pub fn write(self, limits: Limits, out: &mut [u8]) -> Result<usize, Error> {
        self.encode_file(limits, Some(out))
    }
    fn encode_file(self, limits: Limits, out: Option<&mut [u8]>) -> Result<usize, Error> {
        let tracks = self.tracks().map(|t| t.events().map(|e| Event { delta: e.delta, kind: e.kind }));
        encode(self.format(), self.division(), self.track_count(), tracks, limits, out)
    }
}

// Only private, deterministic iterators over immutable sources reach this point.
fn encode<'a, T, I>(format: u16, division: u16, count: usize, tracks: T, limits: Limits, out: Option<&mut [u8]>) -> Result<usize, Error>
where
    T: Iterator<Item = I> + Clone,
    I: Iterator<Item = Event<'a>>,
{
    let p = Place { chunk: Some(0), ..Place::default() };
    p.check(0, Resource::Chunks, 1, limits.chunks as u64)?;
    header(format, count, division, limits)?;
    let mut sink = Sink { out: None, pos: 0, limits, body: None };
    sink.pass(format, division, count, tracks.clone())?;
    if let Some(buf) = out {
        Place::default().check(buf.len(), Resource::OutputBytes, sink.pos as u64, buf.len() as u64)?;
        sink.out = Some(buf);
        sink.pos = 0;
        sink.pass(format, division, count, tracks)?;
    }
    Ok(sink.pos)
}
struct Sink<'a> {
    out: Option<&'a mut [u8]>,
    pos: usize,
    limits: Limits,
    body: Option<usize>,
}
impl Sink<'_> {
    fn put(&mut self, p: Place, b: &[u8]) -> Result<(), Error> {
        // pos is at most usize::MAX and the proposed addition is at most
        // one VLQ-sized payload. Saturation only arises beyond address space.
        let end = (self.pos as u64).saturating_add(b.len() as u64);
        if let Some(start) = self.body {
            let size = end - start as u64;
            if size > u32::MAX as u64 {
                return Err(p.bad(self.pos, Malformed::TrackLength(size)));
            }
            p.check(self.pos, Resource::TrackBytes, size, self.limits.track_bytes as u64)?;
        }
        p.check(self.pos, Resource::OutputBytes, end, self.limits.output_bytes as u64)?;
        p.check(self.pos, Resource::InputBytes, end, self.limits.input_bytes as u64)?;
        let next = self
            .pos
            .checked_add(b.len())
            .ok_or_else(|| p.error(self.pos, Reason::Resource { resource: Resource::OutputBytes, required: u64::MAX, ceiling: usize::MAX as u64 }))?;
        if let Some(buf) = &mut self.out {
            buf[self.pos..next].copy_from_slice(b);
        }
        self.pos = next;
        Ok(())
    }
    fn vlq(&mut self, p: Place, mut v: u32) -> Result<(), Error> {
        let mut bytes = [0; 4];
        let mut i = 3;
        bytes[i] = (v & 127) as u8;
        while v >= 128 {
            i -= 1;
            v >>= 7;
            bytes[i] = ((v & 127) as u8) | 128;
        }
        self.put(p, &bytes[i..])
    }
    fn pass<'a, I: Iterator<Item = Event<'a>>>(
        &mut self,
        format: u16,
        division: u16,
        count: usize,
        tracks: impl Iterator<Item = I>,
    ) -> Result<(), Error> {
        let mut p = Place { chunk: Some(0), ..Place::default() };
        self.put(p, b"MThd\x00\x00\x00\x06")?;
        self.put(p, &format.to_be_bytes())?;
        self.put(p, &(count as u16).to_be_bytes())?;
        self.put(p, &division.to_be_bytes())?;
        let mut total = 0usize;
        for (index, track) in tracks.enumerate() {
            p = Place { chunk: Some(index + 1), track: Some(index), ..Place::default() };
            p.check(self.pos, Resource::Chunks, index as u64 + 2, self.limits.chunks as u64)?;
            self.put(p, b"MTrk\x00\x00\x00\x00")?;
            let start = self.pos;
            self.body = Some(start);
            let mut s = State::default();
            let mut source = track.fuse();
            for ordinal in 0.. {
                let e = match source.next() {
                    Some(e) => e,
                    None if s.ended => break,
                    None => Event { delta: 0, kind: Kind::Meta { ty: 0x2f, payload: &[] } },
                };
                p.event = Some(ordinal);
                if s.ended {
                    return Err(p.bad(self.pos, Malformed::AfterEnd));
                }
                p.tick = Some(s.tick);
                total += 1;
                p.check(self.pos, Resource::Events, total as u64, self.limits.events as u64)?;
                s.advance(&mut p, self.pos, e.delta, self.limits)?;
                self.vlq(p, e.delta)?;
                self.event(p, &mut s, e.kind)?;
            }
            if let Some(buf) = &mut self.out {
                buf[start - 4..start].copy_from_slice(&((self.pos - start) as u32).to_be_bytes());
            }
            self.body = None;
        }
        Ok(())
    }
    fn event(&mut self, p: Place, s: &mut State, kind: Kind<'_>) -> Result<(), Error> {
        use Kind::*;
        let (status, b) = match kind {
            Channel { channel, message } => {
                if channel > 15 {
                    return Err(p.bad(self.pos, Malformed::Channel(channel)));
                }
                use Message::*;
                let (base, a, b) = match message {
                    NoteOff { key, velocity } => (0x80, key, Some(velocity)),
                    NoteOn { key, velocity } => (0x90, key, Some(velocity)),
                    PolyPressure { key, pressure } => (0xa0, key, Some(pressure)),
                    ControlChange { controller, value } => (0xb0, controller, Some(value)),
                    ProgramChange(v) => (0xc0, v, None),
                    ChannelPressure(v) => (0xd0, v, None),
                    PitchBend(v) => (0xe0, (v & 127) as u8, Some((v >> 7) as u8)),
                };
                let status = base | channel;
                let explicit = s.running != Some(status);
                s.status(p, self.pos, status)?;
                if explicit {
                    self.put(p, &[status])?;
                }
                if let PitchBend(v) = message
                    && v > 16383
                {
                    return Err(p.bad(self.pos, Malformed::Bend(v)));
                }
                for d in [Some(a), b].into_iter().flatten() {
                    if d > 127 {
                        return Err(p.bad(self.pos, Malformed::Data(d)));
                    }
                    self.put(p, &[d])?;
                }
                return Ok(());
            }
            Meta { payload, .. } => (0xff, payload),
            Start(b) => (0xf0, b),
            Continue(b) => {
                if s.opening.is_none() {
                    return Err(p.bad(self.pos, Malformed::UnexpectedContinuation));
                }
                (0xf7, b)
            }
            Escape(b) => {
                if s.opening.is_some() {
                    return Err(p.bad(self.pos, Malformed::EscapeDuringExclusive));
                }
                (0xf7, b)
            }
        };
        s.status(p, self.pos, status)?;
        self.put(p, &[status])?;
        if let Meta { ty, .. } = kind {
            s.meta_type(p, self.pos, ty)?;
            self.put(p, &[ty])?;
        }
        if b.len() > MAX as usize {
            return Err(p.bad(self.pos, Malformed::PayloadLength(b.len())));
        }
        p.check(self.pos, Resource::PayloadBytes, b.len() as u64, self.limits.payload_bytes as u64)?;
        self.vlq(p, b.len() as u32)?;
        let at = self.pos;
        self.put(p, b)?;
        if let Meta { ty, .. } = kind { s.fields(p, at, ty, b) } else { s.packet(p, at, b) }
    }
}
