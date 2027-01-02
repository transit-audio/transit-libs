//! Plain WAVE export to private, random-access storage. After closing, enforce
//! the reported length and verify the intended frame count before installation.

/// Wire representation of one scalar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Encoding {
    /// Signed 16-bit integer.
    Pcm16,
    /// Signed 24-bit integer supplied in an i32.
    Pcm24,
    /// Signed 32-bit integer.
    Pcm32,
    /// Bit-preserving IEEE binary32.
    Float32,
}

/// File parameters. Supply channels in ascending assigned bit order followed
/// by any unassigned channels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Format {
    /// Positive sample rate in Hz.
    pub rate: u32,
    /// One through eight channels.
    pub channels: u16,
    /// Speaker assignments in bits 0 through 17. Even explicit zero selects extensible.
    pub mask: Option<u32>,
    /// Storage encoding.
    pub encoding: Encoding,
}

/// Inclusive ceilings, including space and transfers for finalization.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// Total accepted frames.
    pub frames: u64,
    /// Frames per submission.
    pub block_frames: u64,
    /// Maximum padded file size, respecting sink capacity.
    pub extent: u64,
    /// Cumulative scalar examinations.
    pub samples: u64,
    /// Cumulative sink calls.
    pub requests: u64,
    /// Cumulative requested bytes.
    pub bytes: u64,
    /// Sum of samples, requests and bytes.
    pub work: u64,
}

/// Charges incurred, including unsuccessful attempts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cost {
    /// Scalar cells charged during packing.
    pub samples: u64,
    /// Attempted sink calls.
    pub requests: u64,
    /// Bytes requested from the sink.
    pub bytes: u64,
    /// Sum of all three charges.
    pub work: u64,
}

/// First exceeded ceiling.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Limit {
    /// Total frames.
    Frames,
    /// Submission length.
    BlockFrames,
    /// Padded file length.
    Extent,
    /// Scalar examinations.
    Samples,
    /// Sink calls.
    Requests,
    /// Transfer volume.
    Bytes,
    /// Total work.
    Work,
}

/// Rejection before any sink call for this operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// Retry requires a held refusal, current frame offset and audio.
    Retry,
    /// Incorrect plane type, count or lengths.
    Shape,
    /// Submission exceeds declared length.
    Declared,
    /// Layout cannot be represented.
    Capacity,
    /// Caller ceiling exceeded.
    Limit(Limit),
    /// Insufficient packing space.
    Scratch,
    /// First unrepresentable PCM24 sample.
    Range {
        /// Absolute zero-based frame.
        frame: u64,
        /// Zero-based file channel.
        channel: u16,
    },
}

/// Export error. Transfer errors permanently disable further operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error<E> {
    /// Operation unavailable in this state.
    State,
    /// Invalid file parameters.
    Format,
    /// More frames needed to match the declaration.
    Incomplete,
    /// Pre-transfer refusal.
    Refused(Refusal),
    /// Sink reported an unexpected count.
    Short {
        /// Starting byte position.
        offset: u64,
        /// Reported count.
        actual: usize,
    },
    /// Sink failed.
    Io {
        /// Starting byte position.
        offset: u64,
        /// Underlying error.
        cause: E,
    },
}

/// Equal-length channel planes in file order.
#[derive(Debug, Clone, Copy)]
pub enum Planes<'a> {
    /// PCM16 input.
    I16(&'a [&'a [i16]]),
    /// PCM24 or PCM32 input.
    I32(&'a [&'a [i32]]),
    /// Float32 input.
    F32(&'a [&'a [f32]]),
}

/// Planned or completed file layout.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Size {
    /// Audio frames.
    pub frames: u64,
    /// Exact file length including any pad.
    pub bytes: u64,
    /// Whether the layout requires RF64.
    pub rf64: bool,
}

/// Explicit salvage result, potentially shorter than intended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Prefix {
    /// Actual closed layout.
    pub size: Size,
}

/// Random-access destination. Keep private until export and sink close succeed.
pub trait Sink {
    /// Destination error.
    type Failure;
    /// Write at an absolute byte position. Success requires the exact count.
    fn write_at(&mut self, offset: u64, bytes: &[u8]) -> Result<usize, Self::Failure>;
}

const ESCAPE: u64 = u32::MAX as u64;

#[derive(Clone, Copy)]
struct Layout {
    size: Size,
    audio: u64,
}

impl Format {
    fn width(self) -> u16 {
        match self.encoding {
            Encoding::Pcm16 => 2,
            Encoding::Pcm24 => 3,
            Encoding::Pcm32 | Encoding::Float32 => 4,
        }
    }

    fn float(self) -> bool {
        self.encoding == Encoding::Float32
    }

    fn header_len(self) -> u64 {
        if self.float() {
            116
        } else if self.encoding == Encoding::Pcm16 && self.channels <= 2 && self.mask.is_none() {
            80
        } else {
            104
        }
    }

    fn stride(self) -> u16 {
        self.channels * self.width()
    }

    fn valid(self) -> bool {
        let mask = self.mask.unwrap_or(0);
        (1..=8).contains(&self.channels)
            && mask < (1 << 18)
            && mask.count_ones() <= u32::from(self.channels)
            && self.rate != 0
            && self.rate.checked_mul(u32::from(self.stride())).is_some()
    }

    fn layout(self, frames: u64) -> Result<Layout, Refusal> {
        let audio = frames.checked_mul(u64::from(self.stride())).ok_or(Refusal::Capacity)?;
        let bytes = audio.checked_add(self.header_len() + audio % 2).ok_or(Refusal::Capacity)?;
        let rf64 = bytes - 8 >= ESCAPE || audio >= ESCAPE || (self.float() && frames >= ESCAPE);
        Ok(Layout { size: Size { frames, bytes, rf64 }, audio })
    }

    fn header(self) -> [u8; 116] {
        let mut h = [0; 116];
        let end = self.header_len() as usize;
        let classic = end == 80;
        let bits = self.width() * 8;
        h[..4].copy_from_slice(b"RIFF");
        h[4..8].copy_from_slice(&((end - 8) as u32).to_le_bytes());
        h[8..16].copy_from_slice(b"WAVEJUNK");
        h[16] = 28;
        h[48..52].copy_from_slice(b"fmt ");
        h[52] = if classic { 16 } else { 40 };
        h[56..58].copy_from_slice(&(if classic { 1u16 } else { 65534 }).to_le_bytes());
        h[58..60].copy_from_slice(&self.channels.to_le_bytes());
        h[60..64].copy_from_slice(&self.rate.to_le_bytes());
        h[64..68].copy_from_slice(&(self.rate * u32::from(self.stride())).to_le_bytes());
        h[68..70].copy_from_slice(&self.stride().to_le_bytes());
        h[70..72].copy_from_slice(&bits.to_le_bytes());
        if !classic {
            h[72] = 22;
            h[74..76].copy_from_slice(&bits.to_le_bytes());
            h[76..80].copy_from_slice(&self.mask.unwrap_or(0).to_le_bytes());
            h[80] = if self.float() { 3 } else { 1 };
            h[84..96].copy_from_slice(&[0, 0, 16, 0, 128, 0, 0, 170, 0, 56, 155, 113]);
        }
        if self.float() {
            h[96..100].copy_from_slice(b"fact");
            h[100] = 4;
        }
        h[end - 8..end - 4].copy_from_slice(b"data");
        h
    }
}

impl Planes<'_> {
    fn shape(self, format: Format) -> (bool, Option<u64>) {
        fn measure<T>(planes: &[&[T]], channels: u16, matches: bool) -> (bool, Option<u64>) {
            if planes.len() != usize::from(channels) {
                return (true, None);
            }
            let len = planes[0].len();
            let equal = planes.iter().all(|p| p.len() == len);
            (len != 0 || !equal, (matches && equal).then_some(len as u64))
        }
        let c = format.channels;
        match self {
            Self::I16(p) => measure(p, c, format.encoding == Encoding::Pcm16),
            Self::I32(p) => measure(p, c, matches!(format.encoding, Encoding::Pcm24 | Encoding::Pcm32)),
            Self::F32(p) => measure(p, c, format.float()),
        }
    }

    fn pack(self, format: Format, start: u64, output: &mut [u8]) -> Result<(), Refusal> {
        let mut bad = None;
        for (i, frame) in output.chunks_exact_mut(usize::from(format.stride())).enumerate() {
            for (j, cell) in frame.chunks_exact_mut(usize::from(format.width())).enumerate() {
                match self {
                    Self::I16(p) => cell.copy_from_slice(&p[j][i].to_le_bytes()),
                    Self::F32(p) => cell.copy_from_slice(&p[j][i].to_bits().to_le_bytes()),
                    Self::I32(p) => {
                        let n = p[j][i];
                        if format.encoding == Encoding::Pcm24 && !(-8_388_608..=8_388_607).contains(&n) && bad.is_none() {
                            bad = Some(Refusal::Range { frame: start + i as u64, channel: j as u16 });
                        }
                        cell.copy_from_slice(&n.to_le_bytes()[..cell.len()]);
                    }
                }
            }
        }
        bad.map_or(Ok(()), Err)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    New,
    Active,
    Closed,
}

#[derive(Clone, Copy)]
enum Hold {
    Receipt,
    Append(Refusal),
}

impl Hold {
    fn error<E>(self) -> Error<E> {
        match self {
            Self::Receipt => Error::State,
            Self::Append(reason) => Error::Refused(reason),
        }
    }
}

/// Allocation-free exporter. Rejected audio holds the first refusal until
/// a successful nonempty retry or explicit prefix close.
pub struct Writer<S: Sink> {
    sink: S,
    format: Format,
    declared: Option<u64>,
    limits: Limits,
    state: State,
    held: Option<Hold>,
    frames: u64,
    spent: Cost,
}

impl<S: Sink> Writer<S> {
    /// Configure an export without accessing the sink.
    pub fn new(sink: S, format: Format, declared: Option<u64>, limits: Limits) -> Self {
        Self { sink, format, declared, limits, state: State::New, held: None, frames: 0, spent: Cost { samples: 0, requests: 0, bytes: 0, work: 0 } }
    }

    /// Number of fully committed frames.
    pub fn accepted(&self) -> u64 {
        self.frames
    }

    /// Charges to date, excluding future reservations.
    pub fn cost(&self) -> Cost {
        self.spent
    }

    /// Recover the sink without further requests or implicit finalization.
    pub fn into_inner(self) -> S {
        self.sink
    }

    fn bounds(&self, size: Size, block: u64) -> Result<(), Refusal> {
        let l = self.limits;
        if size.frames > l.frames {
            Err(Refusal::Limit(Limit::Frames))
        } else if block > l.block_frames {
            Err(Refusal::Limit(Limit::BlockFrames))
        } else if size.bytes > l.extent {
            Err(Refusal::Limit(Limit::Extent))
        } else {
            Ok(())
        }
    }

    fn reserve(&self, old: Layout, next: Layout) -> Result<(), Refusal> {
        let f = self.format;
        let initial = u128::from(self.state == State::New);
        let payload = u128::from(next.audio - old.audio);
        let samples = u128::from(self.spent.samples) + payload / u128::from(f.width());
        // Both paths pay for packing. Only success pays for a payload transfer.
        let totals = |end: Layout, sent: u128| {
            let pad = u128::from(end.audio % 2);
            let ds = u128::from(end.size.rf64);
            let fact = u128::from(f.float());
            let calls = u128::from(self.spent.requests) + initial + u128::from(sent != 0) + pad + ds + fact + 2;
            let bytes = u128::from(self.spent.bytes) + initial * u128::from(f.header_len()) + sent + pad + 36 * ds + 4 * fact + 12;
            (calls, bytes, samples + calls + bytes)
        };
        let a = totals(next, payload);
        let b = totals(old, 0);
        let l = self.limits;
        for (charge, ceiling, limit) in [
            (samples, l.samples, Limit::Samples),
            (a.0.max(b.0), l.requests, Limit::Requests),
            (a.1.max(b.1), l.bytes, Limit::Bytes),
            (a.2.max(b.2), l.work, Limit::Work),
        ] {
            if charge > u128::from(ceiling) {
                return Err(Refusal::Limit(limit));
            }
        }
        Ok(())
    }

    fn opening(&self) -> Result<(), Error<S::Failure>> {
        if !self.format.valid() {
            return Err(Error::Format);
        }
        let empty = self.format.layout(0).map_err(Error::Refused)?;
        let target = self.format.layout(self.declared.unwrap_or(0)).map_err(Error::Refused)?;
        self.bounds(target.size, 0).map_err(Error::Refused)?;
        self.reserve(empty, empty).map_err(Error::Refused)
    }

    fn plan(&self, block: u64) -> Result<(Layout, Layout), Refusal> {
        if self.declared.is_some_and(|n| block > n - self.frames) {
            return Err(Refusal::Declared);
        }
        let total = self.frames.checked_add(block).ok_or(Refusal::Capacity)?;
        let old = self.format.layout(self.frames)?;
        let next = self.format.layout(total)?;
        self.bounds(next.size, block)?;
        self.reserve(old, next)?;
        Ok((old, next))
    }

    /// Preflight a single additional block and final layout, ignoring any
    /// hold, sample values and scratch space. Does not charge or write.
    pub fn fit(&self, additional_frames: u64) -> Result<Size, Error<S::Failure>> {
        match self.state {
            State::Closed => return Err(Error::State),
            State::New => self.opening()?,
            State::Active => {}
        }
        self.plan(additional_frames).map(|(_, next)| next.size).map_err(Error::Refused)
    }

    fn issue(&mut self, offset: u64, bytes: &[u8]) -> Result<(), Error<S::Failure>> {
        // All additions are covered by the preceding widened reservation.
        self.spent.requests += 1;
        self.spent.bytes += bytes.len() as u64;
        self.spent.work += bytes.len() as u64 + 1;
        let previous = self.state;
        self.state = State::Closed;
        match self.sink.write_at(offset, bytes) {
            Ok(actual) if actual == bytes.len() => {
                self.state = previous;
                Ok(())
            }
            Ok(actual) => Err(Error::Short { offset, actual }),
            Err(cause) => Err(Error::Io { offset, cause }),
        }
    }

    /// Validate parameters and write the empty RIFF template.
    pub fn begin(&mut self) -> Result<(), Error<S::Failure>> {
        if self.state != State::New {
            return Err(Error::State);
        }
        self.opening()?;
        self.issue(0, &self.format.header()[..self.format.header_len() as usize])?;
        self.state = State::Active;
        Ok(())
    }

    /// Submit a complete block using at least one payload's worth of scratch.
    pub fn append(&mut self, planes: Planes<'_>, scratch: &mut [u8]) -> Result<(), Error<S::Failure>> {
        self.submit(None, planes, scratch)
    }

    /// Replace a refused submission at the current frame offset. A shorter
    /// successful retry leaves the remaining frames for a separate append.
    pub fn retry_append(&mut self, frame_offset: u64, planes: Planes<'_>, scratch: &mut [u8]) -> Result<(), Error<S::Failure>> {
        self.submit(Some(frame_offset), planes, scratch)
    }

    fn hold(&mut self, reason: Hold, planes: Planes<'_>) {
        if self.held.is_none() && planes.shape(self.format).0 {
            self.held = Some(reason);
        }
    }

    fn submit(&mut self, retry: Option<u64>, planes: Planes<'_>, scratch: &mut [u8]) -> Result<(), Error<S::Failure>> {
        let result = self.attempt(retry, planes, scratch);
        if let Err(Error::Refused(reason)) = &result {
            self.hold(Hold::Append(*reason), planes);
        }
        result
    }

    fn attempt(&mut self, retry: Option<u64>, planes: Planes<'_>, scratch: &mut [u8]) -> Result<(), Error<S::Failure>> {
        if self.state != State::Active {
            return Err(Error::State);
        }
        if let (None, Some(reason)) = (retry, self.held) {
            return Err(reason.error());
        }
        let (audio, shape) = planes.shape(self.format);
        if let Some(offset) = retry
            && (self.held.is_none() || offset != self.frames || !audio)
        {
            return Err(Error::Refused(Refusal::Retry));
        }
        let count = shape.ok_or(Error::Refused(Refusal::Shape))?;
        if count == 0 {
            return Ok(());
        }
        let (old, next) = self.plan(count).map_err(Error::Refused)?;
        let length = usize::try_from(next.audio - old.audio).map_err(|_| Error::Refused(Refusal::Scratch))?;
        let output = scratch.get_mut(..length).ok_or(Error::Refused(Refusal::Scratch))?;
        let cells = count * u64::from(self.format.channels);
        self.spent.samples += cells;
        self.spent.work += cells;
        planes.pack(self.format, self.frames, output).map_err(Error::Refused)?;
        self.issue(self.format.header_len() + old.audio, output)?;
        self.frames = next.size.frames;
        self.held = None;
        Ok(())
    }

    /// Close a complete export, requiring an exact declared count if supplied.
    pub fn finish(&mut self) -> Result<Size, Error<S::Failure>> {
        if self.state != State::Active {
            return Err(Error::State);
        }
        if let Some(reason) = self.held {
            return Err(reason.error());
        }
        if self.declared.is_some_and(|n| n != self.frames) {
            return Err(Error::Incomplete);
        }
        self.close()
    }

    /// Close only the accepted prefix, even with a pending refusal.
    pub fn finish_prefix(&mut self) -> Result<Prefix, Error<S::Failure>> {
        if self.state != State::Active {
            return Err(Error::State);
        }
        self.close().map(|size| Prefix { size })
    }

    fn close(&mut self) -> Result<Size, Error<S::Failure>> {
        let Layout { size, audio } = self.format.layout(self.frames).map_err(Error::Refused)?;
        let h = self.format.header_len();
        let outer = size.bytes - 8;
        if audio % 2 != 0 {
            self.issue(h + audio, &[0])?;
        }
        if size.rf64 {
            let mut chunk = [0; 36];
            chunk[..4].copy_from_slice(b"ds64");
            chunk[4] = 28;
            chunk[8..16].copy_from_slice(&outer.to_le_bytes());
            chunk[16..24].copy_from_slice(&audio.to_le_bytes());
            chunk[24..32].copy_from_slice(&self.frames.to_le_bytes());
            self.issue(12, &chunk)?;
        }
        let literal = |n: u64| if size.rf64 { u32::MAX } else { n as u32 };
        self.issue(h - 4, &literal(audio).to_le_bytes())?;
        if self.format.float() {
            self.issue(h - 12, &(self.frames.min(ESCAPE) as u32).to_le_bytes())?;
        }
        let mut last = [0; 8];
        last[..4].copy_from_slice(if size.rf64 { b"RF64" } else { b"RIFF" });
        last[4..].copy_from_slice(&literal(outer).to_le_bytes());
        self.issue(0, &last)?;
        self.state = State::Closed;
        Ok(size)
    }
}

// Exercise the actual close path without encoding up to 16 GiB per fault.
// Only the virtual committed offset changes. The test measures cost deltas.
#[cfg(test)]
fn prime<S: Sink>(writer: &mut Writer<S>, frames: u64) {
    writer.frames = frames;
}

#[cfg(test)]
mod finish;

pub mod recovery;
