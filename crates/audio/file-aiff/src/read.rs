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

// Only the reader admits frames and updates the cursor. Both destinations
// receive complete, validated data and have no access to the reader.
trait Destination {
    const PLANAR: bool;

    fn put(&mut self, frame: usize, channel: usize, sample: Sample);

    fn block<const N: usize>(&mut self, first: usize, frames: usize, src: &[u8], decode: impl Fn([u8; N]) -> Sample);
}

struct Raw<'a> {
    slots: &'a mut [Sample],
    channels: usize,
}

impl Destination for Raw<'_> {
    const PLANAR: bool = false;

    fn put(&mut self, frame: usize, channel: usize, sample: Sample) {
        self.slots[frame * self.channels + channel] = sample;
    }

    fn block<const N: usize>(&mut self, first: usize, frames: usize, src: &[u8], decode: impl Fn([u8; N]) -> Sample) {
        let dst = &mut self.slots[first * self.channels..(first + frames) * self.channels];
        for (slot, &word) in dst.iter_mut().zip(src.as_chunks::<N>().0) {
            *slot = decode(word);
        }
    }
}

struct Planar<'a, 'b> {
    planes: &'a mut [&'b mut [f32]],
    scale: f32,
}

fn normalized(sample: Sample, scale: f32) -> f32 {
    let Sample::Signed(code) = sample else { unreachable!() };
    // Integer conversion rounds once to nearest with ties to even. Scaling
    // by an exact power of two keeps every nonzero result normal.
    code as f32 * scale
}

fn planar_block<const N: usize>(planes: &mut [&mut [f32]], first: usize, scale: f32, src: &[u8], decode: impl Fn([u8; N]) -> Sample) {
    let words = src.as_chunks::<N>().0;
    let channels = planes.len();
    for (c, plane) in planes.iter_mut().enumerate() {
        let dst = &mut plane[first..];
        for (slot, &word) in dst.iter_mut().zip(words[c..].iter().step_by(channels)) {
            *slot = normalized(decode(word), scale);
        }
    }
}

impl Destination for Planar<'_, '_> {
    const PLANAR: bool = true;

    fn put(&mut self, frame: usize, channel: usize, sample: Sample) {
        self.planes[channel][frame] = normalized(sample, self.scale);
    }

    fn block<const N: usize>(&mut self, first: usize, _frames: usize, src: &[u8], decode: impl Fn([u8; N]) -> Sample) {
        planar_block(self.planes, first, self.scale, src, decode);
    }
}

/// Incremental decoder. Caller supplies at least one frame of byte scratch.
/// Use [Reader::progress] also after failure to recover the completed prefix.
/// Work charges one step per window or seek plus one unit per input byte.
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
        let channels = usize::from(self.layout.channels);
        self.window(offset, bytes, eof, out.len(), Raw { slots: out, channels })
    }

    /// Research only. Read signed PCM into equal-length channel planes in file
    /// order. Unsupported layouts and invalid plane shapes return None without
    /// changing the reader. Otherwise progress and failures follow [Self::read].
    pub fn read_signed_planar(
        &mut self,
        offset: u64,
        bytes: &[u8],
        eof: bool,
        out: &mut [&mut [f32]],
    ) -> Option<core::result::Result<Progress, ReadError>> {
        let channels = usize::from(self.layout.channels);
        if !matches!(self.layout.encoding, Encoding::SignedBig | Encoding::SignedLittle) || out.len() != channels {
            return None;
        }
        let capacity = out[0].len();
        let slots = capacity.checked_mul(channels)?;
        if out.iter().any(|plane| plane.len() != capacity) {
            return None;
        }
        let scale = f32::from_bits((128 - u32::from(self.layout.precision)) << 23);
        Some(self.window(offset, bytes, eof, slots, Planar { planes: out, scale }))
    }

    fn commit(&mut self, frames: usize) {
        self.fill = 0;
        self.frame += frames as u32;
        self.produced += frames;
    }

    // Only padding-free formats enter this path. On a failed probe, leave
    // state untouched so frame-by-frame charges recover the exact prefix.
    fn contiguous<D: Destination>(&mut self, bytes: &[u8], capacity: usize, out: &mut D) {
        let stride = self.scratch.len();
        let bytes = &bytes[self.consumed..];
        let frames = (bytes.len() / stride).min(capacity - self.produced).min(usize::try_from(self.layout.frames - self.frame).unwrap_or(usize::MAX));
        if frames == 0 {
            return;
        }
        let n = frames * stride;
        let mut meter = self.meter;
        if meter.examine(n as u64).is_err() {
            return;
        }
        let src = &bytes[..n];
        let first = self.produced;
        match (self.layout.encoding, self.layout.precision) {
            (Encoding::SignedBig, 24) => out.block::<3>(first, frames, src, |[a, b, c]| Sample::Signed(i32::from_be_bytes([a, b, c, 0]) >> 8)),
            (Encoding::Float32, 32) => out.block::<4>(first, frames, src, |word| Sample::Float32(u32::from_be_bytes(word))),
            (Encoding::SignedLittle, 24) => out.block::<3>(first, frames, src, |[a, b, c]| Sample::Signed(i32::from_le_bytes([0, a, b, c]) >> 8)),
            (Encoding::SignedBig, 16) => out.block::<2>(first, frames, src, |word| Sample::Signed(i32::from(i16::from_be_bytes(word)))),
            (Encoding::SignedLittle, 16) => out.block::<2>(first, frames, src, |word| Sample::Signed(i32::from(i16::from_le_bytes(word)))),
            (Encoding::SignedBig, 32) => out.block::<4>(first, frames, src, |word| Sample::Signed(i32::from_be_bytes(word))),
            (Encoding::SignedLittle, 32) => out.block::<4>(first, frames, src, |word| Sample::Signed(i32::from_le_bytes(word))),
            _ => unreachable!(),
        }
        self.scratch.copy_from_slice(&src[n - stride..]);
        self.meter = meter;
        self.consumed += n;
        self.commit(frames);
    }

    fn window<D: Destination>(
        &mut self,
        offset: u64,
        bytes: &[u8],
        eof: bool,
        slots: usize,
        mut out: D,
    ) -> core::result::Result<Progress, ReadError> {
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
        if slots < channels {
            return Err(ReadError::Input(Error::Capacity { required: channels as u64 }));
        }
        if !slots.is_multiple_of(channels) {
            return Err(ReadError::Input(Error::Shape));
        }
        let capacity = slots / channels;
        let width = usize::from(self.layout.sample_bytes);
        let shift = 8 * self.layout.sample_bytes - self.layout.precision;
        let little = self.layout.encoding == Encoding::SignedLittle;
        let low = if little { 0 } else { width - 1 };
        let mut bulk = if D::PLANAR {
            matches!(self.layout.precision, 16 | 24 | 32)
        } else {
            matches!((self.layout.encoding, self.layout.precision), (Encoding::SignedBig, 24) | (Encoding::Float32, 32))
        };
        while self.produced < capacity && self.frame < self.layout.frames {
            // A leading partial frame finishes through the common staging
            // path before the single bulk attempt for this window.
            if bulk && self.fill == 0 {
                bulk = false;
                self.contiguous(bytes, capacity, &mut out);
                if self.produced == capacity || self.frame == self.layout.frames {
                    break;
                }
            }
            let n = (bytes.len() - self.consumed).min(self.scratch.len() - self.fill);
            self.meter.examine(n as u64).map_err(ReadError::Input)?;
            self.scratch[self.fill..self.fill + n].copy_from_slice(&bytes[self.consumed..self.consumed + n]);
            self.fill += n;
            self.consumed += n;
            if self.fill < self.scratch.len() {
                break;
            }
            if shift != 0
                && let Some(channel) = self.scratch.chunks_exact(width).position(|s| s[low] & ((1 << shift) - 1) != 0)
            {
                let loc = Location { frame: self.frame, channel: channel as u16 };
                self.warning.get_or_insert(loc);
                if self.padding == Padding::Reject {
                    self.rejected = Some(loc);
                    return Err(ReadError::Noncanonical(loc));
                }
            }
            for (channel, src) in self.scratch.chunks_exact(width).enumerate() {
                let push = |word: u64, &byte: &u8| (word << 8) | u64::from(byte);
                let word = if little { src.iter().rev().fold(0, push) } else { src.iter().fold(0, push) };
                let sample = match self.layout.encoding {
                    Encoding::Float32 => Sample::Float32(word as u32),
                    Encoding::Float64 => Sample::Float64(word),
                    _ => Sample::Signed(((word as i32) << (32 - width * 8)) >> (32 - self.layout.precision)),
                };
                out.put(self.produced, channel, sample);
            }
            self.commit(1);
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
