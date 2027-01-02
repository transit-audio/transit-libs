use super::*;

pub(crate) const VERSION: u32 = 0xa2805140;

#[derive(Clone, Copy)]
enum Stage {
    Form,
    Header,
    Common,
    Version,
    Sound,
    Skip,
}

/// One transition. A completed layout is available through [Inspector::layout].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Inspection {
    pub consumed: usize,
    pub need: Option<Need>,
}

/// Incremental walk from byte zero. With a known source length, skipped bodies
/// need never be supplied. Otherwise feed every byte and retain a way to replay
/// sound ranges. Discard the inspector after errors other than [Error::Stale].
/// Optional storage records each omitted identifier once per occurrence,
/// in order, or fails on capacity.
pub struct Inspector<'a> {
    revision: Revision,
    mode: SizeMode,
    length: Option<u64>,
    sequential: bool,
    omitted_ids: Option<&'a mut [[u8; 4]]>,
    count: usize,
    meter: Meter,
    stage: Stage,
    buf: [u8; 23],
    filled: usize,
    pos: u64,
    goal: u64,
    end: u64,
    body: u64,
    size: u64,
    next: u64,
    aifc: bool,
    version: bool,
    extended: bool,
    common: Option<Layout>,
    sound: Option<Sound>,
    done: bool,
}

fn bad(field: Field, offset: u64) -> Error {
    Error::Malformed { field, offset }
}

impl<'a> Inspector<'a> {
    /// A known length certifies the existence of every byte below that length.
    pub fn new(revision: Revision, mode: SizeMode, limits: Limits, length: Option<u64>, omitted_ids: Option<&'a mut [[u8; 4]]>) -> Self {
        Self {
            revision,
            mode,
            length,
            sequential: length.is_none(),
            omitted_ids,
            count: 0,
            meter: Meter::new(limits),
            stage: Stage::Form,
            buf: [0; 23],
            filled: 0,
            pos: 0,
            goal: 12,
            end: 0,
            body: 0,
            size: 0,
            next: 0,
            aifc: false,
            version: false,
            extended: false,
            common: None,
            sound: None,
            done: false,
        }
    }

    pub fn usage(&self) -> Resources {
        self.meter.used
    }
    pub fn omitted(&self) -> Option<&[[u8; 4]]> {
        self.omitted_ids.as_deref().map(|ids| &ids[..self.count])
    }
    pub fn layout(&self) -> Option<&Layout> {
        self.common.as_ref().filter(|_| self.done)
    }

    /// Current request. The first request covers the FORM header and type.
    pub fn need(&self) -> Option<Need> {
        (!self.done).then_some(Need { offset: self.pos, bytes: self.goal - self.pos })
    }

    /// Signals when to arrange replay or random access, starting at the sound
    /// header. An initially unknown length requires replay in either order for
    /// nonempty sound. Data preceding COMM also signals a possible need before
    /// the frame count is known. A known-length source may skip by seeking.
    pub fn replay_needed(&self) -> bool {
        match &self.common {
            None => self.sound.is_some(),
            Some(c) => c.frames != 0 && (c.sound_before_common || (self.sequential && (self.sound.is_some() || c.sound.is_some()))),
        }
    }

    /// Supply bytes at the requested offset. Set eof only if the window ends
    /// exactly at physical EOF. Reuse the unconsumed suffix when offsets match.
    /// Each step handles at most one field group or one sequential skip.
    pub fn feed(&mut self, window: Window<'_>, eof: bool) -> Result<Inspection> {
        self.revision.check(window.revision)?;
        let Window { at: offset, bytes, .. } = window;
        if self.done {
            return Err(Error::Closed);
        }
        self.meter.window(bytes.len() as u64)?;
        self.meter.scratch(23)?;
        if offset != self.pos {
            return Err(Error::WrongOffset { expected: self.pos });
        }
        let supplied = add(offset, bytes.len() as u64)?;
        if eof {
            self.length = Some(self.length.map_or(supplied, |len| len.min(supplied)));
        }
        self.check_end()?;
        let n = (self.goal - self.pos).min(bytes.len() as u64);
        let consumed = n as usize;
        self.meter.extent(self.goal)?;
        if matches!(self.stage, Stage::Skip) {
            self.meter.skipped(add(self.meter.used.skipped, n)?)?;
        } else {
            self.meter.examine(n)?;
            self.buf[self.filled..self.filled + consumed].copy_from_slice(&bytes[..consumed]);
            self.filled += consumed;
        }
        self.pos += n;
        if self.pos == self.goal {
            self.filled = 0;
            match self.stage {
                Stage::Form => {
                    if self.word(0) != *b"FORM" {
                        return Err(bad(Field::Form, 0));
                    }
                    let len = self.length_field(4)?;
                    if len < 4 {
                        return Err(bad(Field::Form, 4));
                    }
                    self.end = 8 + len;
                    self.aifc = match &self.word(8) {
                        b"AIFF" => false,
                        b"AIFC" => true,
                        _ => return Err(bad(Field::Container, 8)),
                    };
                    self.check_end()?;
                    self.meter.extent(self.end)?;
                    self.advance()?;
                }
                Stage::Header => self.header()?,
                Stage::Skip => self.advance()?,
                stage => {
                    match stage {
                        Stage::Common => self.parse_common()?,
                        Stage::Version => {
                            let v = u32::from_be_bytes(self.word(0));
                            if v != VERSION {
                                return Err(Error::UnsupportedVersion(v));
                            }
                            self.version = true;
                        }
                        Stage::Sound => {
                            let start = self.pos + u64::from(u32::from_be_bytes(self.word(0)));
                            let end = self.body + self.size;
                            if start > end {
                                return Err(bad(Field::Offset, self.body));
                            }
                            self.sound = Some(Sound {
                                chunk: self.body - 8..end,
                                offset_bytes: self.pos..start,
                                audio: start..start,
                                slack: start..end,
                                pad: end..self.next,
                                block_size: u32::from_be_bytes(self.word(4)),
                            });
                        }
                        _ => unreachable!(),
                    }
                    self.skip()?;
                }
            }
        }
        Ok(Inspection { consumed, need: self.need() })
    }

    fn check_end(&self) -> Result<()> {
        let required = self.end.max(self.goal);
        if let Some(length) = self.length.filter(|&len| len < required) {
            return Err(Error::Truncated(Need { offset: length, bytes: required - length }));
        }
        Ok(())
    }

    fn word(&self, i: usize) -> [u8; 4] {
        [self.buf[i], self.buf[i + 1], self.buf[i + 2], self.buf[i + 3]]
    }

    fn length_field(&mut self, offset: u64) -> Result<u64> {
        let n = u32::from_be_bytes(self.word(4));
        if n > i32::MAX as u32 {
            if self.mode == SizeMode::Strict {
                return Err(Error::UnsignedRequired { offset });
            }
            self.extended = true;
        }
        Ok(u64::from(n))
    }

    fn header(&mut self) -> Result<()> {
        self.meter.chunks(add(self.meter.used.chunks, 1)?)?;
        self.body = self.pos;
        self.size = self.length_field(self.pos - 4)?;
        self.next = self.pos + self.size + (self.size & 1);
        if self.next > self.end {
            return Err(bad(Field::Child, self.pos - 4));
        }
        let (stage, len) = match &self.word(0) {
            b"COMM" if self.common.is_none() => {
                if (self.aifc && self.size < 24) || (!self.aifc && self.size != 18) {
                    return Err(bad(Field::Common, self.pos - 4));
                }
                (Stage::Common, if self.aifc { 23 } else { 18 })
            }
            b"SSND" if self.sound.is_none() => {
                if self.size < 8 {
                    return Err(bad(Field::Sound, self.pos - 4));
                }
                (Stage::Sound, 8)
            }
            b"FVER" if self.aifc && !self.version => {
                if self.size != 4 {
                    return Err(bad(Field::Version, self.pos - 4));
                }
                (Stage::Version, 4)
            }
            b"COMM" | b"SSND" => return Err(bad(Field::Duplicate, self.pos - 8)),
            b"FVER" if self.aifc => return Err(bad(Field::Duplicate, self.pos - 8)),
            id => {
                self.meter.metadata_bytes(add(self.meter.used.metadata_bytes, self.size)?)?;
                self.meter.descriptors(add(self.meter.used.descriptors, 1)?)?;
                if let Some(omitted_ids) = &mut self.omitted_ids {
                    *omitted_ids.get_mut(self.count).ok_or(Error::Capacity { required: self.count as u64 + 1 })? = *id;
                    self.count += 1;
                }
                return self.skip();
            }
        };
        self.stage = stage;
        self.goal = self.pos + len;
        Ok(())
    }

    fn skip(&mut self) -> Result<()> {
        self.stage = Stage::Skip;
        self.goal = self.next;
        if self.length.is_some() {
            self.meter.skipped(add(self.meter.used.skipped, self.next - self.pos)?)?;
            self.pos = self.next;
        }
        if self.pos == self.next {
            self.advance()?;
        }
        Ok(())
    }

    fn advance(&mut self) -> Result<()> {
        if self.pos < self.end {
            if self.end - self.pos < 8 {
                return Err(bad(Field::Child, self.pos));
            }
            self.stage = Stage::Header;
            self.goal = self.pos + 8;
            return Ok(());
        }
        let c = self.common.as_mut().ok_or(bad(Field::Missing, self.end))?;
        if self.aifc && !self.version {
            return Err(bad(Field::Version, self.end));
        }
        if let Some(mut sound) = self.sound.take() {
            let stop = add(sound.audio.start, u64::from(c.frames) * u64::from(c.stride))?;
            if stop > sound.chunk.end {
                return Err(bad(Field::Payload, sound.chunk.start + 4));
            }
            sound.audio.end = stop;
            sound.slack.start = stop;
            c.sound = Some(sound);
        } else if c.frames != 0 {
            return Err(bad(Field::Sound, self.end));
        }
        c.unsigned_required = self.extended;
        self.done = true;
        Ok(())
    }

    fn parse_common(&mut self) -> Result<()> {
        let b = &self.buf;
        let channels = u16::from_be_bytes([b[0], b[1]]);
        if channels == 0 || channels > 32767 {
            return Err(bad(Field::Channels, self.body));
        }
        let frames = u32::from_be_bytes(self.word(2));
        self.meter.channels(channels.into())?;
        self.meter.frames(frames.into())?;
        let bits = u16::from_be_bytes([b[6], b[7]]);
        let mut raw = [0; 10];
        raw.copy_from_slice(&b[8..18]);
        let rate = Rate(raw);
        let (m, _) = rate.parts();
        let e = u16::from_be_bytes([b[8], b[9]]);
        if e == 0 && m > 0 && m < 1 << 63 {
            return Err(Error::SubnormalRate);
        }
        if !(1..32767).contains(&e) || m < 1 << 63 {
            return Err(bad(Field::Rate, self.body + 8));
        }
        let code = if self.aifc {
            let desc = u64::from(b[22]) + 1;
            if self.size != 22 + desc + (desc & 1) {
                return Err(bad(Field::Description, self.body + 22));
            }
            Some(self.word(18))
        } else {
            None
        };
        let (encoding, valid) = match code.as_ref() {
            None | Some(b"NONE" | b"twos") => (Encoding::SignedBig, (1..=32).contains(&bits)),
            Some(b"in24") => (Encoding::SignedBig, bits == 24),
            Some(b"in32") => (Encoding::SignedBig, bits == 32),
            Some(b"sowt") => (Encoding::SignedLittle, (1..=32).contains(&bits)),
            Some(b"fl32" | b"FL32") => (Encoding::Float32, bits == 32),
            Some(b"fl64" | b"FL64") => (Encoding::Float64, bits == 64),
            Some(id) => return Err(Error::UnsupportedEncoding(*id)),
        };
        if !valid {
            return Err(bad(Field::Precision, self.body + 6));
        }
        let sample_bytes = bits.div_ceil(8) as u8;
        self.common = Some(Layout {
            revision: self.revision,
            container: if self.aifc { Container::Aifc } else { Container::Aiff },
            version: self.aifc.then_some(VERSION),
            code,
            encoding,
            precision: bits as u8,
            sample_bytes,
            rate,
            channels,
            frames,
            stride: u32::from(channels) * u32::from(sample_bytes),
            sound: None,
            form_end: self.end,
            unsigned_required: self.extended,
            sound_before_common: self.sound.is_some(),
        });
        Ok(())
    }
}
