use super::*;

/// Raw samples in interleaved channel order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sample {
    Signed(i32),
    Float32(u32),
    Float64(u64),
}

/// Policy for unused low bits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Padding {
    Warn,
    Reject,
}

/// Zero-based sample coordinate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Location {
    pub frame: u32,
    pub channel: u16,
}

/// Exact progress, including any bytes retained for an unfinished frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Progress {
    pub consumed: usize,
    pub produced: usize,
    pub next_frame: u32,
    pub need: Option<Need>,
    /// First noncanonical sample encountered since creation, including seeks.
    pub warning: Option<Location>,
}

/// A rejected frame stays buffered. Seek to discard it or retry elsewhere.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadError {
    Input(Error),
    Noncanonical(Location),
}

/// Incremental decoder. Caller supplies at least one frame of byte scratch.
/// Use [Reader::progress] also after failure to recover the completed prefix.
/// Work charges one step per window or seek plus one unit per buffered byte.
/// Strict rejection caches its location until a successful seek, so a retry
/// costs one window step without repeating sample validation.
pub struct Reader<'a> {
    layout: &'a Layout,
    scratch: &'a mut [u8],
    padding: Padding,
    meter: Meter,
    start: u64,
    frame: u32,
    fill: usize,
    consumed: usize,
    produced: usize,
    warning: Option<Location>,
    rejected: Option<Location>,
}

impl<'a> Reader<'a> {
    /// Starts a new access budget. No bytes are processed on construction failure.
    pub fn new(layout: &'a Layout, padding: Padding, limits: Limits, scratch: &'a mut [u8]) -> Result<Self> {
        let mut meter = Meter::new(limits);
        meter.channels(layout.channels.into())?;
        meter.frames(layout.frames.into())?;
        meter.extent(layout.form_end)?;
        let width = layout.sample_bytes;
        let bits = layout.precision;
        if layout.channels == 0
            || width != bits.div_ceil(8)
            || layout.stride != u32::from(width) * u32::from(layout.channels)
            || !match layout.encoding {
                Encoding::Float32 => bits == 32,
                Encoding::Float64 => bits == 64,
                _ => (1..=32).contains(&bits),
            }
        {
            return Err(Error::Shape);
        }
        let start = layout.sound.as_ref().map_or(layout.form_end, |s| s.audio.start);
        let end = add(start, u64::from(layout.stride) * u64::from(layout.frames))?;
        if end > layout.form_end || layout.sound.as_ref().is_none_or(|s| s.audio.end != end) && layout.frames != 0 {
            return Err(Error::Shape);
        }
        let required = u64::from(layout.stride);
        meter.scratch(required)?;
        if (scratch.len() as u64) < required {
            return Err(Error::Capacity { required });
        }
        Ok(Self {
            layout,
            scratch: &mut scratch[..required as usize],
            padding,
            meter,
            start,
            frame: 0,
            fill: 0,
            consumed: 0,
            produced: 0,
            warning: None,
            rejected: None,
        })
    }

    pub fn usage(&self) -> Resources {
        self.meter.used
    }

    // Construction checked the entire audio extent. A frame index through
    // the end sentinel and any buffered prefix stay within that extent.
    fn next_byte(&self) -> u64 {
        self.start + u64::from(self.frame) * u64::from(self.layout.stride) + self.fill as u64
    }

    /// Source bytes and destination frames from the last read or seek,
    /// including failed calls. Every seek reports zero for both counts.
    pub fn progress(&self) -> Progress {
        let need = (self.frame < self.layout.frames).then(|| Need { offset: self.next_byte(), bytes: (self.scratch.len() - self.fill) as u64 });
        Progress { consumed: self.consumed, produced: self.produced, next_frame: self.frame, need, warning: self.warning }
    }

    /// Seek to a frame start or the position just past the last frame.
    /// Charge cumulative skipped bytes in either direction from the next
    /// unread byte, after any partial or rejected frame bytes already staged.
    /// A successful seek discards those bytes. Failure preserves the cursor,
    /// buffered data, rejection and skipped total. Attempts still cost work.
    pub fn seek(&mut self, frame: u32) -> Result<Progress> {
        self.produced = 0;
        self.consumed = 0;
        self.meter.step()?;
        if frame > self.layout.frames {
            return Err(Error::Shape);
        }
        let target = add(self.start, u64::from(frame) * u64::from(self.layout.stride))?;
        let distance = target.abs_diff(self.next_byte());
        self.meter.skipped(add(self.meter.used.skipped, distance)?)?;
        self.frame = frame;
        self.fill = 0;
        self.rejected = None;
        Ok(self.progress())
    }

    /// Destination must hold a positive whole number of frames, measured in
    /// samples. Feed the requested range. EOF refers to the end of this window.
    /// A full destination leaves remaining input unconsumed.
    pub fn read(&mut self, offset: u64, bytes: &[u8], eof: bool, out: &mut [Sample]) -> core::result::Result<Progress, ReadError> {
        self.consumed = 0;
        self.produced = 0;
        self.meter.window(bytes.len() as u64).map_err(ReadError::Input)?;
        if let Some(loc) = self.rejected {
            return Err(ReadError::Noncanonical(loc));
        }
        let Some(need) = self.progress().need else {
            return Ok(self.progress());
        };
        if need.offset != offset {
            return Err(ReadError::Input(Error::WrongOffset { expected: need.offset }));
        }
        add(offset, bytes.len() as u64).map_err(ReadError::Input)?;
        let channels = usize::from(self.layout.channels);
        if out.len() < channels {
            return Err(ReadError::Input(Error::Capacity { required: channels as u64 }));
        }
        if !out.len().is_multiple_of(channels) {
            return Err(ReadError::Input(Error::Shape));
        }
        for dest in out.chunks_exact_mut(channels) {
            if self.frame == self.layout.frames {
                break;
            }
            let n = (bytes.len() - self.consumed).min(self.scratch.len() - self.fill);
            self.meter.examine(n as u64).map_err(ReadError::Input)?;
            self.scratch[self.fill..self.fill + n].copy_from_slice(&bytes[self.consumed..self.consumed + n]);
            self.fill += n;
            self.consumed += n;
            if self.fill < self.scratch.len() {
                break;
            }
            let width = usize::from(self.layout.sample_bytes);
            let shift = 8 * self.layout.sample_bytes - self.layout.precision;
            if shift != 0 {
                let low = if self.layout.encoding == Encoding::SignedLittle { 0 } else { width - 1 };
                if let Some(channel) = self.scratch.chunks_exact(width).position(|s| s[low] & ((1 << shift) - 1) != 0) {
                    let loc = Location { frame: self.frame, channel: channel as u16 };
                    self.warning.get_or_insert(loc);
                    if self.padding == Padding::Reject {
                        self.rejected = Some(loc);
                        return Err(ReadError::Noncanonical(loc));
                    }
                }
            }
            for (slot, src) in dest.iter_mut().zip(self.scratch.chunks_exact(width)) {
                let mut word = 0u64;
                for (i, &byte) in src.iter().enumerate() {
                    let index = if self.layout.encoding == Encoding::SignedLittle { i } else { width - 1 - i };
                    word |= u64::from(byte) << (8 * index);
                }
                *slot = match self.layout.encoding {
                    Encoding::Float32 => Sample::Float32(word as u32),
                    Encoding::Float64 => Sample::Float64(word),
                    _ => Sample::Signed(((word as i32) << (32 - width * 8)) >> (32 - self.layout.precision)),
                };
            }
            self.fill = 0;
            self.frame += 1;
            self.produced += 1;
        }
        let p = self.progress();
        if eof
            && self.consumed == bytes.len()
            && let Some(missing) = p.need
        {
            return Err(ReadError::Input(Error::Truncated(missing)));
        }
        Ok(p)
    }
}
