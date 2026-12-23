use super::*;
use core::num::NonZeroU32;

/// A fresh, empty, seekable destination. Return the actual count on short
/// writes. An error means no bytes of this call were confirmed written.
pub trait Sink {
    type Failure;
    fn write_at(&mut self, offset: u64, bytes: &[u8]) -> core::result::Result<usize, Self::Failure>;
}

/// Export encoding and container.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Aiff16,
    Aiff24,
    Aiff32,
    AifcFloat32,
}

impl Format {
    fn width(self) -> u64 {
        match self {
            Self::Aiff16 => 2,
            Self::Aiff24 => 3,
            _ => 4,
        }
    }
    fn header(self) -> u64 {
        if self == Self::AifcFloat32 { 72 } else { 54 }
    }
}

/// File capacity or session failure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FitError {
    FrameCount,
    SoundLength,
    FormLength,
    Policy(Error),
}

impl From<Error> for FitError {
    fn from(e: Error) -> Self {
        Self::Policy(e)
    }
}

/// Final extent including pad, excluding any external storage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Size {
    pub bytes: u64,
    pub frames: u32,
    pub unsigned_required: bool,
}

/// Sink failures include the failing absolute position. Short writes include
/// the actual count for that call. Both leave the writer permanently closed.
#[derive(Debug)]
pub enum WriteError<E> {
    Fit(FitError),
    Input(Error),
    OutOfWidth(Location),
    Nonfinite(Location),
    Short { offset: u64, expected: usize, actual: usize },
    Io { offset: u64, cause: E },
}

impl<E> From<Error> for WriteError<E> {
    fn from(e: Error) -> Self {
        Self::Input(e)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Ready,
    Active,
    Closed,
}

/// Fresh structural export only. Call [Writer::begin], then [Writer::append]
/// for each complete block, then [Writer::finish] once. Track incomplete
/// files externally. A crash may leave partial samples, provisional counts
/// or partially patched headers, including bytes resembling valid files.
/// Completion implies neither atomicity nor durable storage.
///
/// Work includes one unit per admitted operation, per header byte, per
/// sample byte examined (including rejected samples) and per patch byte.
/// An admitted append examines the full block once, even on sample rejection.
/// Each retry needs the entire payload budget again.
/// An odd payload reserves one unit for its eventual pad. Charge that unit
/// exactly once, either when a validated append cancels the pending pad
/// or when finish writes it. A failed validation leaves that unit available
/// to finish the previous prefix. Fit queries consume no work.
pub struct Writer<S> {
    sink: S,
    format: Format,
    channels: u16,
    hz: NonZeroU32,
    mode: SizeMode,
    meter: Meter,
    frames: u32,
    state: State,
}

impl<S: Sink> Writer<S> {
    /// No destination calls until begin. The sink must initially be empty.
    pub fn new(sink: S, format: Format, channels: u16, hz: NonZeroU32, mode: SizeMode, limits: Limits) -> Self {
        Self { sink, format, channels, hz, mode, meter: Meter::new(limits), frames: 0, state: State::Ready }
    }
    pub fn usage(&self) -> Resources {
        self.meter.used
    }
    pub fn accepted(&self) -> u32 {
        self.frames
    }
    /// Recover the destination even after failure or abandonment.
    pub fn into_inner(self) -> S {
        self.sink
    }

    fn stride(&self) -> u64 {
        self.format.width() * u64::from(self.channels)
    }
    fn position(&self) -> u64 {
        self.format.header() + self.stride() * u64::from(self.frames)
    }

    /// Check one additional packed block against file and session ceilings.
    /// Zero frames checks finish alone, plus begin if still required.
    /// Includes pad handling for the current and proposed prefix as described
    /// on [Writer]. Caller storage and destination I/O can still fail.
    pub fn fit(&self, additional: u64) -> core::result::Result<Size, FitError> {
        if self.state == State::Closed {
            return Err(Error::Closed.into());
        }
        if !(1..=32767).contains(&self.channels) {
            return Err(Error::Shape.into());
        }
        let frames = additional.checked_add(u64::from(self.frames)).and_then(|n| u32::try_from(n).ok()).ok_or(FitError::FrameCount)?;
        let payload = u64::from(frames) * self.stride();
        let bytes = self.format.header() + payload + (payload & 1);
        let max = if self.mode == SizeMode::Strict { i32::MAX as u64 } else { u32::MAX as u64 };
        if payload + 8 > max {
            return Err(FitError::SoundLength);
        }
        if bytes - 8 > max {
            return Err(FitError::FormLength);
        }
        let mut m = self.meter;
        m.channels(self.channels.into())?;
        m.frames(frames.into())?;
        m.extent(bytes)?;
        m.chunks(if self.format == Format::AifcFloat32 { 3 } else { 2 })?;
        let header = if self.state == State::Ready { self.format.header() + 1 } else { 0 };
        let delta = additional * self.stride();
        m.block_bytes(delta)?;
        m.scratch(delta.max(72))?;
        m.inspected(add(m.used.inspected, delta)?)?;
        let pad = (self.position() | payload) & 1;
        m.work(add(m.used.work, header + delta + u64::from(additional != 0) + 13 + pad)?)?;
        Ok(Size { bytes, frames, unsigned_required: bytes - 8 > i32::MAX as u64 })
    }

    fn send(&mut self, offset: u64, data: &[u8]) -> core::result::Result<(), WriteError<S::Failure>> {
        self.state = State::Closed;
        let actual = self.sink.write_at(offset, data).map_err(|cause| WriteError::Io { offset, cause })?;
        if actual != data.len() {
            return Err(WriteError::Short { offset, expected: data.len(), actual });
        }
        self.state = State::Active;
        Ok(())
    }

    /// Reserve fixed fields and write provisional counts.
    pub fn begin(&mut self) -> core::result::Result<(), WriteError<S::Failure>> {
        if self.state != State::Ready {
            return Err(Error::Closed.into());
        }
        self.fit(0).map_err(WriteError::Fit)?;
        let h = self.format.header() as usize;
        let float = self.format == Format::AifcFloat32;
        self.meter.channels(self.channels.into())?;
        self.meter.chunks(if float { 3 } else { 2 })?;
        self.meter.scratch(72)?;
        self.meter.work(h as u64 + 1)?;
        self.meter.extent(h as u64)?;
        let mut b = [0u8; 72];
        b[..4].copy_from_slice(b"FORM");
        let c = if float {
            b[8..16].copy_from_slice(b"AIFCFVER");
            b[16..20].copy_from_slice(&4u32.to_be_bytes());
            b[20..24].copy_from_slice(&VERSION.to_be_bytes());
            b[50..54].copy_from_slice(b"fl32");
            24
        } else {
            b[8..12].copy_from_slice(b"AIFF");
            12
        };
        b[c..c + 4].copy_from_slice(b"COMM");
        b[c + 7] = if float { 24 } else { 18 };
        b[c + 8..c + 10].copy_from_slice(&self.channels.to_be_bytes());
        b[c + 15] = (8 * self.format.width()) as u8;
        let hz = self.hz.get();
        let power = hz.ilog2();
        b[c + 16..c + 18].copy_from_slice(&(16383 + power as u16).to_be_bytes());
        b[c + 18..c + 26].copy_from_slice(&(u64::from(hz) << (63 - power)).to_be_bytes());
        b[h - 16..h - 12].copy_from_slice(b"SSND");
        self.send(0, &b[..h])
    }

    /// One interleaved block, with explicit channel count and frame count.
    /// Scratch must hold exactly the packed payload or more. Refusals leave
    /// file state unchanged. Once admitted, the whole encoded payload is
    /// charged to inspection and work, plus one work step. Scratch may change.
    /// The earliest invalid sample determines the error. Check [Self::fit]
    /// before retrying. Validation failure preserves the budget to finish.
    pub fn append(&mut self, channels: u16, frames: u32, samples: &[Sample], scratch: &mut [u8]) -> core::result::Result<(), WriteError<S::Failure>> {
        if self.state != State::Active {
            return Err(Error::Closed.into());
        }
        if channels != self.channels || frames == 0 || samples.len() as u64 != u64::from(channels) * u64::from(frames) {
            return Err(Error::Shape.into());
        }
        let size = self.fit(frames.into()).map_err(WriteError::Fit)?;
        let required = u64::from(frames) * self.stride();
        if (scratch.len() as u64) < required {
            return Err(Error::Capacity { required }.into());
        }
        self.meter.block_bytes(required)?;
        self.meter.scratch(required)?;
        self.meter.step()?;
        self.meter.examine(required)?;
        let packed = &mut scratch[..required as usize];
        let failure = match self.format {
            Format::Aiff16 => pack::<2>(packed, samples, |sample| match sample {
                Sample::Signed(v) => (v as u32, if v as i16 as i32 == v { VALID } else { OUT_OF_WIDTH }),
                _ => (0, WRONG_KIND),
            }),
            Format::Aiff24 => pack::<3>(packed, samples, |sample| match sample {
                Sample::Signed(v) => (v as u32, if (-8_388_608..=8_388_607).contains(&v) { VALID } else { OUT_OF_WIDTH }),
                _ => (0, WRONG_KIND),
            }),
            Format::Aiff32 => pack::<4>(packed, samples, |sample| match sample {
                Sample::Signed(v) => (v as u32, VALID),
                _ => (0, WRONG_KIND),
            }),
            Format::AifcFloat32 => pack::<4>(packed, samples, |sample| match sample {
                Sample::Float32(bits) => (bits, if bits & 0x7f80_0000 == 0x7f80_0000 { NONFINITE } else { VALID }),
                _ => (0, WRONG_KIND),
            }),
        };
        if let Some((i, reason)) = failure {
            let channels = usize::from(channels);
            let loc = Location { frame: self.frames + (i / channels) as u32, channel: (i % channels) as u16 };
            return Err(match reason {
                OUT_OF_WIDTH => WriteError::OutOfWidth(loc),
                NONFINITE => WriteError::Nonfinite(loc),
                _ => Error::Shape.into(),
            });
        }
        let position = self.position();
        if position & required & 1 != 0 {
            self.meter.step()?;
        }
        self.meter.frames(size.frames.into())?;
        self.meter.extent(size.bytes)?;
        self.send(position, packed)?;
        self.frames = size.frames;
        Ok(())
    }

    /// Pad the payload and patch frame count, SSND length and FORM length.
    pub fn finish(&mut self) -> core::result::Result<Size, WriteError<S::Failure>> {
        if self.state != State::Active {
            return Err(Error::Closed.into());
        }
        let size = self.fit(0).map_err(WriteError::Fit)?;
        let end = self.position();
        let h = self.format.header();
        self.meter.work(add(self.meter.used.work, 13 + (end & 1))?)?;
        if end & 1 != 0 {
            self.send(end, &[0])?;
        }
        self.send(if self.format == Format::AifcFloat32 { 34 } else { 22 }, &self.frames.to_be_bytes())?;
        self.send(h - 12, &((end - h + 8) as u32).to_be_bytes())?;
        self.send(4, &((size.bytes - 8) as u32).to_be_bytes())?;
        self.state = State::Closed;
        Ok(size)
    }
}

const VALID: u8 = 0;
const OUT_OF_WIDTH: u8 = 1;
const NONFINITE: u8 = 2;
const WRONG_KIND: u8 = 3;

// Keep diagnostics local to a group. Only the first failing group needs a
// location search, and it searches the flags without rereading samples.
fn pack<const WIDTH: usize>(dst: &mut [u8], samples: &[Sample], encode: impl Fn(Sample) -> (u32, u8)) -> Option<(usize, u8)> {
    const GROUP: usize = 32;
    let mut first = None;
    for (group, (out, input)) in dst.chunks_mut(GROUP * WIDTH).zip(samples.chunks(GROUP)).enumerate() {
        let mut reasons = [VALID; GROUP];
        let mut errors = VALID;
        for ((slot, sample), flag) in out.as_chunks_mut::<WIDTH>().0.iter_mut().zip(input).zip(&mut reasons) {
            let (word, reason) = encode(*sample);
            slot.copy_from_slice(&word.to_be_bytes()[4 - WIDTH..]);
            *flag = reason;
            errors |= reason;
        }
        if errors != VALID && first.is_none() {
            first = reasons.iter().position(|&reason| reason != VALID).map(|i| (group * GROUP + i, reasons[i]));
        }
    }
    first
}
