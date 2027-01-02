use super::*;
use core::num::NonZeroU32;

#[cfg(test)]
mod capacity;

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

/// Salvaged audio, distinct from completion of the intended export.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Prefix {
    /// Final extent and accepted frame count.
    pub size: Size,
}

/// Sink failures include the failing absolute position. Short writes include
/// the actual count for that call. Both leave the writer permanently closed.
#[derive(Debug)]
pub enum WriteError<E> {
    /// No unresolved submission at the requested frame offset.
    Retry,
    Fit(FitError),
    Input(Error),
    OutOfWidth(Location),
    Nonfinite(Location),
    Short {
        offset: u64,
        expected: usize,
        actual: usize,
    },
    Io {
        offset: u64,
        cause: E,
    },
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

// A sink failure closes the writer and never needs to be copied.
#[derive(Clone, Copy)]
enum Refusal {
    Retry,
    Fit(FitError),
    Input(Error),
    OutOfWidth(Location),
    Nonfinite(Location),
}

impl From<Error> for Refusal {
    fn from(value: Error) -> Self {
        Self::Input(value)
    }
}

impl<E> From<Refusal> for WriteError<E> {
    fn from(value: Refusal) -> Self {
        match value {
            Refusal::Retry => Self::Retry,
            Refusal::Fit(e) => Self::Fit(e),
            Refusal::Input(e) => Self::Input(e),
            Refusal::OutOfWidth(at) => Self::OutOfWidth(at),
            Refusal::Nonfinite(at) => Self::Nonfinite(at),
        }
    }
}

enum Invalid {
    Width,
    Nonfinite,
    Shape,
}

// Specialize the packed width once per block. Only failing samples require
// recording a position, and only the first failure is reported.
fn pack<const N: usize>(
    samples: &[Sample],
    packed: &mut [u8],
    convert: impl Fn(Sample) -> core::result::Result<[u8; N], Invalid>,
) -> Option<(usize, Invalid)> {
    let mut first = None;
    for (i, (&sample, slot)) in samples.iter().zip(packed.as_chunks_mut::<N>().0).enumerate() {
        match convert(sample) {
            Ok(bytes) => *slot = bytes,
            Err(kind) => {
                first.get_or_insert((i, kind));
            }
        }
    }
    first
}

fn signed<const N: usize>(sample: Sample) -> core::result::Result<[u8; N], Invalid> {
    let Sample::Signed(value) = sample else {
        return Err(Invalid::Shape);
    };
    let shift = (4 - N) * 8;
    if (value << shift) >> shift != value {
        return Err(Invalid::Width);
    }
    let mut bytes = [0; N];
    bytes.copy_from_slice(&value.to_be_bytes()[4 - N..]);
    Ok(bytes)
}

/// Fresh structural export only. Call [Writer::begin], then [Writer::append]
/// for each complete block, then [Writer::finish] once. Track incomplete
/// files externally. A crash may leave partial samples, provisional counts
/// or partially patched headers, including bytes resembling valid files.
/// Completion implies neither atomicity nor durable storage.
///
/// Work includes one unit per admitted operation, per header byte, per
/// encoded sample byte examined (including rejected blocks) and per patch byte.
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
    refused: Option<Refusal>,
}

impl<S: Sink> Writer<S> {
    /// No destination calls until begin. The sink must initially be empty.
    pub fn new(sink: S, format: Format, channels: u16, hz: NonZeroU32, mode: SizeMode, limits: Limits) -> Self {
        Self { sink, format, channels, hz, mode, meter: Meter::new(limits), frames: 0, state: State::Ready, refused: None }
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
    /// Scratch must hold the packed payload. After admission, validation
    /// examines every sample once and reports the first error in frame and
    /// channel order. A mismatched sample variant returns [Error::Shape].
    /// Rejection charges one work step plus the full encoded byte count
    /// and adds that byte count to inspected. Scratch may change. The
    /// accepted prefix and its finalization reserve remain available.
    pub fn append(&mut self, channels: u16, frames: u32, samples: &[Sample], scratch: &mut [u8]) -> core::result::Result<(), WriteError<S::Failure>> {
        self.submit(None, channels, frames, samples, scratch)
    }

    /// Replace a refused submission at [Self::accepted]. A split retry
    /// commits only the supplied frames. The caller owns the remainder.
    pub fn retry_append(
        &mut self,
        frame_offset: u32,
        channels: u16,
        frames: u32,
        samples: &[Sample],
        scratch: &mut [u8],
    ) -> core::result::Result<(), WriteError<S::Failure>> {
        self.submit(Some(frame_offset), channels, frames, samples, scratch)
    }

    fn submit(
        &mut self,
        retry_frame: Option<u32>,
        channels: u16,
        frames: u32,
        samples: &[Sample],
        scratch: &mut [u8],
    ) -> core::result::Result<(), WriteError<S::Failure>> {
        let admission = self.admit(retry_frame, channels, frames, samples, scratch);
        let (size, len) = admission.inspect_err(|&cause| {
            if self.state == State::Active && (frames != 0 || !samples.is_empty()) {
                self.refused.get_or_insert(cause);
            }
        })?;
        self.send(self.position(), &scratch[..len])?;
        self.frames = size.frames;
        self.refused = None;
        Ok(())
    }

    fn admit(
        &mut self,
        retry_frame: Option<u32>,
        channels: u16,
        frames: u32,
        samples: &[Sample],
        scratch: &mut [u8],
    ) -> core::result::Result<(Size, usize), Refusal> {
        if self.state != State::Active {
            return Err(Error::Closed.into());
        }
        match (retry_frame, self.refused) {
            (None, Some(first)) => return Err(first),
            (Some(at), held) if held.is_none() || at != self.frames => return Err(Refusal::Retry),
            _ => {}
        }
        if channels != self.channels || frames == 0 || samples.len() as u64 != u64::from(channels) * u64::from(frames) {
            return Err(Error::Shape.into());
        }
        let size = self.fit(frames.into()).map_err(Refusal::Fit)?;
        let required = u64::from(frames) * self.stride();
        if (scratch.len() as u64) < required {
            return Err(Error::Capacity { required }.into());
        }
        self.meter.block_bytes(required)?;
        self.meter.scratch(required)?;
        self.meter.step()?;
        self.meter.examine(required)?;
        let packed = &mut scratch[..required as usize];
        let error = match self.format {
            Format::Aiff16 => pack(samples, packed, signed::<2>),
            Format::Aiff24 => pack(samples, packed, signed::<3>),
            Format::Aiff32 => pack(samples, packed, signed::<4>),
            Format::AifcFloat32 => pack(samples, packed, |sample| {
                let Sample::Float32(bits) = sample else {
                    return Err(Invalid::Shape);
                };
                if bits & 0x7f80_0000 == 0x7f80_0000 {
                    return Err(Invalid::Nonfinite);
                }
                Ok(bits.to_be_bytes())
            }),
        };
        if let Some((i, kind)) = error {
            let loc = Location { frame: self.frames + (i / usize::from(channels)) as u32, channel: (i % usize::from(channels)) as u16 };
            return Err(match kind {
                Invalid::Width => Refusal::OutOfWidth(loc),
                Invalid::Nonfinite => Refusal::Nonfinite(loc),
                Invalid::Shape => Error::Shape.into(),
            });
        }
        let position = self.position();
        if position & required & 1 != 0 {
            self.meter.step()?;
        }
        self.meter.frames(size.frames.into())?;
        self.meter.extent(size.bytes)?;
        Ok((size, packed.len()))
    }

    /// Pad the payload and patch frame count, SSND length and FORM length.
    pub fn finish(&mut self) -> core::result::Result<Size, WriteError<S::Failure>> {
        if self.state == State::Active
            && let Some(first) = self.refused
        {
            return Err(first.into());
        }
        self.close()
    }

    /// Deliberately finalize only the accepted frames, even after refusal.
    pub fn finish_prefix(&mut self) -> core::result::Result<Prefix, WriteError<S::Failure>> {
        self.close().map(|size| Prefix { size })
    }

    fn close(&mut self) -> core::result::Result<Size, WriteError<S::Failure>> {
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
