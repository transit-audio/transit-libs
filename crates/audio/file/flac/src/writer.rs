use crate::audio_digest::AudioDigest;
use crate::{Fault, Point, Tags, fault};
use transit_audio_pcm::SignedWidth;

#[path = "writer_frame.rs"]
mod frame;

const B: usize = 4096;
const MAX_SAMPLES: u64 = (1 << 36) - 1;
const MASK: &str = "WAVEFORMATEXTENSIBLE_CHANNEL_MASK";

/// Suggested number of reserved seek records (73,728 payload bytes).
pub const DEFAULT_POINTS: usize = 4096;

/// Frame search budget. Neither option changes the decoded samples.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Effort {
    /// Independent channels, orders through two and one Rice partition.
    Fast,
    /// Includes stereo decorrelation, orders through four and up to 256 partitions.
    Balanced,
}

/// Immutable description of signed, right-justified planar input.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Format {
    /// Sample frames per second, 1 through 1,048,575.
    pub rate: u32,
    /// Number of planes, 1 through 8, in stream order.
    pub channels: u8,
    /// Signed sample width, 16, 20, 24 or 32.
    pub bits: u8,
    /// Encoder search policy.
    pub effort: Effort,
    /// Absent selects standard ordering. Set bits 0..=17 name leading
    /// channels in ascending order. Remaining channels are unassigned.
    pub mask: Option<u32>,
}

/// Lifetime ceilings. Set each independently, including the rewrites at close.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WriteLimits {
    /// Maximum accepted sample frames, clamped to 2^36 - 1.
    pub samples: u64,
    /// Maximum logical end offset.
    pub extent: u64,
    /// Maximum writes issued.
    pub requests: u64,
    /// Maximum bytes issued.
    pub bytes: u64,
    /// Maximum work units. See [WriteCost].
    pub work: u64,
    /// Maximum initial prefix bytes including the marker and all metadata.
    pub metadata: u64,
}

/// First exhausted resource in the most recent planning attempt.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WriteLimit {
    /// Total sample frames.
    Samples,
    /// Logical stream length.
    Extent,
    /// Operation write count accumulated over the stream.
    Requests,
    /// Total transferred bytes including rewrites.
    Bytes,
    /// Computational work.
    Work,
    /// Combined metadata size.
    Metadata,
    /// 24-bit comment block length.
    Comment,
}

/// Cumulative charges, including unsuccessful requests and input validation.
///
/// Work is an algorithmic budget. Each header of a submitted plane or tag
/// costs one unit. Each submitted sample cell costs one to inspect and one
/// to ingest (copy, pack and hash). Vendor and field contents including keys
/// cost one per byte to inspect. Validation is prepaid by phase even on
/// early rejection. Constant-time API checks are free. Each issued write
/// costs one plus its byte count. Encoding a block costs 155 * 4096 units
/// per searched signal (four for balanced stereo, channel count otherwise),
/// covering the worst-case number of Rice quotient contributions. This
/// charge includes setup, differences, partition reductions, mode selection,
/// bit emission and CRCs. Each compaction costs the slot count. Future
/// frame and closing costs are reserved separately until performed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WriteCost {
    /// Number of issued writes.
    pub requests: u64,
    /// Bytes lent for writing.
    pub bytes: u64,
    /// Work charged so far.
    pub work: u64,
}

/// Minimum caller buffer lengths, excluding the separately selected seek capacity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Requirements {
    /// Pending signed i32 cells.
    pub pending: usize,
    /// Frame bytes, reused for digest input and metadata.
    pub encoded: usize,
    /// Signed i64 cells for transforms, Rice sums and chosen parameters.
    pub scratch: usize,
}

/// Exclusive workspace. Oversized data buffers are accepted.
pub struct WriteSpace<'a> {
    /// Block storage in channel-major order.
    pub pending: &'a mut [i32],
    /// Staging buffer for encoded bytes and PCM packing.
    pub encoded: &'a mut [u8],
    /// Numerical workspace.
    pub scratch: &'a mut [i64],
    /// Length selects the exact table capacity, 1..=932067.
    /// Real records occupy the front, with absolute byte offsets.
    pub points: &'a mut [Point],
}

/// Salvaged audio, distinct from completion of the intended export.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Prefix {
    /// Final metadata for the accepted samples only.
    pub summary: Summary,
}

/// Report returned after confirmation of the final total-sample rewrite.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Summary {
    /// Total sample frames.
    pub samples: u64,
    /// Encoded FLAC frames, including any short last frame.
    pub frames: u64,
    /// Logical end, exclusive. The caller owns any necessary truncation.
    pub end: u64,
    /// Smallest complete frame in bytes.
    pub min_frame: u32,
    /// Largest complete frame in bytes.
    pub max_frame: u32,
    /// MD5 of interleaved, byte-extended little-endian audio.
    pub digest: [u8; 16],
    /// Final seek spacing in FLAC frames.
    pub stride: u64,
    /// Real seek records.
    pub points: usize,
    /// Number of stride doublings.
    pub thinnings: u64,
    /// Sample frames from the last retained point to the exclusive end.
    pub tail_gap: u64,
    /// Whether the stream conforms to the streamable subset.
    pub subset: bool,
}

fn mask_valid(value: u32, channels: u8) -> bool {
    value < 1 << 18 && value.count_ones() <= u32::from(channels)
}

/// Read the speaker override across all fields, including those already
/// visited by the caller. Scanning a rewound copy preserves the caller's
/// position. An explicit zero leaves every channel unassigned. Malformed
/// or conflicting values report the field name's byte offset within the
/// comment payload.
pub fn channel_mask(tags: Tags<'_>, channels: u8) -> Result<Option<u32>, Fault> {
    let tags = tags.rewound();
    if !(1..=8).contains(&channels) {
        return Err(fault("U.Mask", 0, 0));
    }
    let mut at = 12 + tags.vendor().len() as u64;
    let mut found = None;
    for (name, text) in tags {
        if name.eq_ignore_ascii_case(MASK) {
            let bad = || fault("U.Mask", at, 0);
            let hex = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")).filter(|s| !s.is_empty()).ok_or_else(bad)?;
            let value = hex.chars().try_fold(0u32, |n, ch| n.checked_mul(16)?.checked_add(ch.to_digit(16)?)).ok_or_else(bad)?;
            if !mask_valid(value, channels) || found.is_some_and(|v| v != value) {
                return Err(bad());
            }
            found = Some(value);
        }
        at += 5 + name.len() as u64 + text.len() as u64;
    }
    Ok(found)
}

fn bound(f: Format, count: u64) -> u64 {
    17 + u64::from(f.channels) + (count * u64::from(f.channels) * u64::from(f.bits)).div_ceil(8)
}

/// Validate the format and size all buffers except the point reservation.
/// Products fit 32-bit usize by the channel, width and fixed block bounds.
/// The byte span also holds a full block of sign-extended PCM.
pub fn requirements(format: Format) -> Result<Requirements, Fault> {
    let f = format;
    if !(1..=8).contains(&f.channels) || !(1..=1048575).contains(&f.rate) || !matches!(f.bits, 16 | 20 | 24 | 32) {
        return Err(fault("W.Range", 0, 0));
    }
    if f.mask.is_some_and(|v| !mask_valid(v, f.channels)) {
        return Err(fault("U.Mask", 0, 0));
    }
    let pending = B * usize::from(f.channels);
    Ok(Requirements {
        pending,
        encoded: (bound(f, B as u64) as usize).max(pending * usize::from(f.bits).div_ceil(8)),
        scratch: frame::scratch_len(f),
    })
}

#[derive(PartialEq)]
enum State {
    Fresh,
    Ready,
    Poisoned,
    Closed,
}

/// A fixed-block native FLAC encoder. Drive each operation to completion.
/// The sink must start empty or be managed by the caller to the exact end.
/// A failed write may have modified any part of its range. Never resume a
/// poisoned writer. Closing is neither implicit nor atomic.
pub struct Writer<'a> {
    f: Format,
    limits: WriteLimits,
    space: WriteSpace<'a>,
    width: SignedWidth,
    state: State,
    cost: WriteCost,
    limit: Option<WriteLimit>,
    refused: Option<(Fault, Option<WriteLimit>)>,
    first: u64,
    end: u64,
    frames: u64,
    samples: u64,
    pending: usize,
    min: u32,
    max: u32,
    stride: u64,
    used: usize,
    thinnings: u64,
    hash: AudioDigest,
    digest: [u8; 16],
}

fn detail(rule: &'static str, at: u64, declared: u64, observed: u64) -> Fault {
    let mut e = fault(rule, at, 0);
    e.declared = Some(declared);
    e.observed = Some(observed);
    e
}

impl<'a> Writer<'a> {
    /// Check all storage and settings without writing to the sink.
    pub fn new(format: Format, mut limits: WriteLimits, space: WriteSpace<'a>) -> Result<Self, Fault> {
        let r = requirements(format)?;
        for (have, need) in
            [(space.pending.len(), r.pending), (space.encoded.len(), r.encoded), (space.scratch.len(), r.scratch), (space.points.len(), 1)]
        {
            if have < need {
                return Err(detail("B.Storage", 0, need as u64, have as u64));
            }
        }
        if space.points.len() > 932067 {
            return Err(detail("W.Range", 0, 932067, space.points.len() as u64));
        }
        limits.samples = limits.samples.min(MAX_SAMPLES);
        Ok(Self {
            f: format,
            limits,
            space,
            width: SignedWidth::new(format.bits).ok_or_else(|| fault("W.Range", 0, 0))?,
            state: State::Fresh,
            cost: WriteCost::default(),
            limit: None,
            refused: None,
            first: 0,
            end: 0,
            frames: 0,
            samples: 0,
            pending: 0,
            min: u32::MAX,
            max: 0,
            stride: u64::from(format.rate).div_ceil(B as u64),
            used: 0,
            thinnings: 0,
            hash: AudioDigest::new(),
            digest: [0; 16],
        })
    }
    /// Accepted sample frames, including buffered input after successful append.
    pub fn samples(&self) -> u64 {
        self.samples
    }
    /// True after a write failure or an abandoned operation with writes.
    pub fn poisoned(&self) -> bool {
        self.state == State::Poisoned
    }
    /// All charges including preflight work.
    pub fn cost(&self) -> WriteCost {
        self.cost
    }
    /// Resource causing W.Fit. Fault fields give its ceiling and required
    /// amount (saturated at u64::MAX).
    pub fn refusal(&self) -> Option<WriteLimit> {
        self.limit
    }

    fn enter(&mut self, state: State) -> Result<(), Fault> {
        self.limit = None;
        if self.poisoned() {
            Err(fault("I.Write", self.end, 0))
        } else if self.state != state {
            Err(fault("W.State", self.end, 0))
        } else {
            Ok(())
        }
    }

    fn check(&mut self, k: WriteLimit, max: u64, need: u128) -> Result<(), Fault> {
        if need > u128::from(max) {
            self.limit = Some(k);
            return Err(detail("W.Fit", self.end, max, need.min(u128::from(u64::MAX)) as u64));
        }
        Ok(())
    }

    fn frame_work(&self) -> u64 {
        155 * B as u64 * frame::signals(self.f) as u64
    }

    // Totals are bounded by 2^36 samples, 2^24 frames, 2^20 slots and
    // at most 24 thinnings. No reservation product approaches u64::MAX.
    fn reserve(&self, n: u64) -> (u64, WriteCost) {
        if n == 0 && self.frames == 0 {
            return (0, WriteCost::default());
        }
        let blocks = n.div_ceil(B as u64);
        let tail = n % B as u64;
        let audio = (n / B as u64) * bound(self.f, B as u64) + if tail == 0 { 0 } else { bound(self.f, tail) };
        let mut stride = self.stride;
        let capacity = self.space.points.len() as u64;
        let mut compact = 0;
        while (self.frames + blocks).div_ceil(stride) > capacity {
            stride *= 2;
            compact += capacity;
        }
        let points = (self.frames + blocks).div_ceil(stride);
        let requests = blocks + points + 3;

        let bytes = audio + 18 * points + 27;
        (audio, WriteCost { requests, bytes, work: compact + blocks * self.frame_work() + requests + bytes })
    }

    fn inspect(&mut self, n: u128) -> Result<(), Fault> {
        let (_, reserve) = self.reserve(self.pending as u64);
        self.check(WriteLimit::Work, self.limits.work, u128::from(self.cost.work) + n + u128::from(reserve.work))?;
        self.cost.work += n as u64;
        Ok(())
    }

    fn fit(&mut self, extent: u64, extra: WriteCost) -> Result<(), Fault> {
        let l = self.limits;
        self.check(WriteLimit::Extent, l.extent, u128::from(extent))?;
        self.check(WriteLimit::Requests, l.requests, u128::from(self.cost.requests) + u128::from(extra.requests))?;
        self.check(WriteLimit::Bytes, l.bytes, u128::from(self.cost.bytes) + u128::from(extra.bytes))?;
        self.check(WriteLimit::Work, l.work, u128::from(self.cost.work) + u128::from(extra.work))
    }

    /// Plan the prefix, preserving tag order and duplicates. None selects
    /// the vendor transit-audio-file-flac. Supply any mask through [Format].
    pub fn open<'w>(&'w mut self, vendor: Option<&'w str>, tags: &'w [(&'w str, &'w str)]) -> Result<Operation<'w, 'a, ()>, Fault> {
        self.enter(State::Fresh)?;
        let vendor = vendor.unwrap_or("transit-audio-file-flac");
        self.inspect(tags.len() as u128)?;
        let mut payload = 8 + vendor.len() as u128;
        let mut requests = 3 + self.space.points.len() as u64 + u64::from(!vendor.is_empty());
        for &(key, value) in tags {
            payload += 5 + key.len() as u128 + value.len() as u128;
            requests += 2 + u64::from(!key.is_empty()) + u64::from(!value.is_empty());
        }
        self.inspect(payload - 8 - 5 * tags.len() as u128)?;
        for &(key, _) in tags {
            if key.eq_ignore_ascii_case(MASK) {
                return Err(fault("U.Mask", 0, 0));
            }
            if key.bytes().any(|b| !(32..=126).contains(&b) || b == b'=') {
                return Err(fault("W.Range", 0, 0));
            }
        }
        if let Some(m) = self.f.mask {
            payload += 5 + MASK.len() as u128 + 2 + u128::from(digits(m));
            requests += 1;
        }
        self.check(WriteLimit::Comment, 0xffffff, payload)?;
        let bytes = 50 + 18 * self.space.points.len() as u64 + payload as u64;
        self.check(WriteLimit::Metadata, self.limits.metadata, bytes.into())?;
        self.fit(bytes, WriteCost { requests, bytes, work: requests + bytes })?;
        Ok(Operation::new(self, Action::Open { vendor, tags, payload: payload as u32, cursor: 0 }, |w| {
            w.first = w.end;
            w.state = State::Ready
        }))
    }

    /// Preflight a complete submission of equally long planes. Empty input
    /// with the configured channel count is legal. No write seeks backwards.
    pub fn append<'w>(&'w mut self, planes: &'w [&'w [i32]]) -> Result<Operation<'w, 'a, ()>, Fault> {
        self.submit(None, planes)
    }

    /// Resolve a refused or unstarted submission at [Self::samples].
    /// Drive the operation to completion. Track any split remainder.
    pub fn retry_append<'w>(&'w mut self, frame_offset: u64, planes: &'w [&'w [i32]]) -> Result<Operation<'w, 'a, ()>, Fault> {
        self.submit(Some(frame_offset), planes)
    }

    fn check_refusal(&mut self) -> Result<(), Fault> {
        if let Some((first, limit)) = self.refused {
            self.limit = limit;
            return Err(first);
        }
        Ok(())
    }

    fn empty(&self, planes: &[&[i32]]) -> bool {
        planes.len() == usize::from(self.f.channels) && planes.iter().all(|p| p.is_empty())
    }

    fn submit<'w>(&'w mut self, retry_frame: Option<u64>, planes: &'w [&'w [i32]]) -> Result<Operation<'w, 'a, ()>, Fault> {
        let admission = self.admit(retry_frame, planes);
        // A returned operation can be forgotten before its first step.
        if self.state == State::Ready && self.refused.is_none() && !self.empty(planes) {
            let cause = admission.err().unwrap_or_else(|| fault("W.Unfinished", self.end, 0));
            self.refused = Some((cause, self.limit));
        }
        admission?;
        Ok(Operation::new(self, Action::Append { planes, pos: 0 }, |w| {
            w.state = State::Ready;
        }))
    }

    fn admit(&mut self, retry_frame: Option<u64>, planes: &[&[i32]]) -> Result<(), Fault> {
        self.enter(State::Ready)?;
        match retry_frame {
            Some(at) if self.refused.is_none() || at != self.samples || self.empty(planes) => return Err(fault("W.State", self.end, 0)),
            Some(_) => {}
            None => self.check_refusal()?,
        }
        if planes.len() != usize::from(self.f.channels) {
            return Err(detail("W.Range", self.end, self.f.channels.into(), planes.len() as u64));
        }
        self.inspect(planes.len() as u128)?;
        let n = planes[0].len();
        for (i, p) in planes.iter().enumerate() {
            if p.len() != n {
                let mut e = detail("W.Range", self.end, n as u64, p.len() as u64);
                e.channel = Some(i as u8);
                return Err(e);
            }
        }
        self.check(WriteLimit::Samples, self.limits.samples, u128::from(self.samples) + n as u128)?;
        let cells = n as u64 * u64::from(self.f.channels);
        self.inspect(cells.into())?;
        let shift = 32 - self.f.bits;
        for (i, p) in planes.iter().enumerate() {
            if p.iter().any(|&s| (s << shift) >> shift != s) {
                let mut e = fault("W.Range", self.end, 0);
                e.channel = Some(i as u8);
                return Err(e);
            }
        }
        let (audio, mut plan) = self.reserve(self.pending as u64 + n as u64);
        plan.work += cells;
        self.fit(self.end + audio, plan)
    }

    /// Drain pending samples and patch the front of the stream. Empty audio
    /// returns W.Empty with the writer still ready to accept samples.
    pub fn finish(&mut self) -> Result<Operation<'_, 'a, Summary>, Fault> {
        self.enter(State::Ready)?;
        self.check_refusal()?;
        self.close(Self::summary)
    }

    /// Finalize only the accepted samples, including any buffered tail.
    pub fn finish_prefix(&mut self) -> Result<Operation<'_, 'a, Prefix>, Fault> {
        self.enter(State::Ready)?;
        self.close(|w| Prefix { summary: w.summary() })
    }

    fn close<T>(&mut self, complete: fn(&mut Self) -> T) -> Result<Operation<'_, 'a, T>, Fault> {
        if self.samples == 0 {
            return Err(fault("W.Empty", self.end, 0));
        }
        Ok(Operation::new(self, Action::Finish { cursor: 0 }, complete))
    }

    fn summary(&mut self) -> Summary {
        self.state = State::Closed;
        Summary {
            samples: self.samples,
            frames: self.frames,
            end: self.end,
            min_frame: self.min,
            max_frame: self.max,
            digest: self.digest,
            stride: self.stride,
            points: self.used,
            thinnings: self.thinnings,
            tail_gap: self.samples - self.space.points[self.used - 1].sample,
            subset: self.f.mask.is_none() && frame::rate(self.f.rate) != 0,
        }
    }

    // Pack through the shared checked PCM path, before reusing the same
    // byte buffer for the compressed frame.
    fn ingest(&mut self, planes: &[&[i32]], first: usize, n: usize) -> Result<(), Fault> {
        let cells = n * planes.len();
        self.cost.work += cells as u64;
        let bytes = &mut self.space.encoded[..cells * self.width.bytes()];
        self.width.pack_le(planes, first, bytes).map_err(|_| fault("W.Range", self.end, 0))?;
        self.hash.update(bytes);
        for (i, p) in planes.iter().enumerate() {
            let start = i * B + self.pending;
            self.space.pending[start..start + n].copy_from_slice(&p[first..first + n]);
        }
        self.pending += n;
        Ok(())
    }

    fn acknowledge_frame(&mut self, len: u32) {
        let points = &mut *self.space.points;
        while self.frames.is_multiple_of(self.stride) {
            if self.used < points.len() {
                points[self.used] = Point { sample: self.frames * B as u64, offset: self.end, block: self.pending as u16 };
                self.used += 1;
                break;
            }
            self.cost.work += self.used as u64;
            self.used = self.used.div_ceil(2);
            for i in 1..self.used {
                points[i] = points[2 * i]
            }
            self.stride *= 2;
            self.thinnings += 1;
        }
        self.frames += 1;
        self.pending = 0;
        self.min = self.min.min(len);
        self.max = self.max.max(len);
        self.end += u64::from(len);
    }

    fn packed(&self, total: u64) -> [u8; 8] {
        ((u64::from(self.f.rate) << 44) | (u64::from(self.f.channels - 1) << 41) | (u64::from(self.f.bits - 1) << 36) | total).to_be_bytes()
    }

    fn prefix(&mut self) {
        let packed = self.packed(0);
        let b = &mut self.space.encoded[..46];
        b.fill(0);
        b[..4].copy_from_slice(b"fLaC");
        b[7] = 34;
        b[8] = 16;
        b[10] = 16;
        b[18..26].copy_from_slice(&packed);
        b[42] = 3;
        b[43..46].copy_from_slice(&(18 * self.space.points.len() as u32).to_be_bytes()[1..]);
    }

    fn patch(&mut self, index: usize) -> Option<(u64, usize)> {
        let used = self.used;
        if index < used {
            let p = self.space.points[index];
            let b = &mut self.space.encoded[..18];
            b[..8].copy_from_slice(&p.sample.to_be_bytes());
            b[8..16].copy_from_slice(&(p.offset - self.first).to_be_bytes());
            b[16..].copy_from_slice(&p.block.to_be_bytes());
            return Some((46 + 18 * index as u64, 18));
        }
        match index - used {
            0 => {
                self.space.encoded[..3].copy_from_slice(&self.min.to_be_bytes()[1..]);
                self.space.encoded[3..6].copy_from_slice(&self.max.to_be_bytes()[1..]);
                Some((12, 6))
            }
            1 => {
                self.digest = core::mem::replace(&mut self.hash, AudioDigest::new()).finish();
                self.space.encoded[..16].copy_from_slice(&self.digest);
                Some((26, 16))
            }
            2 => {
                let packed = self.packed(self.samples);
                self.space.encoded[..5].copy_from_slice(&packed[3..]);
                Some((21, 5))
            }
            _ => None,
        }
    }
}

fn digits(m: u32) -> u32 {
    (32 - m.leading_zeros()).div_ceil(4).max(1)
}

fn mask_field(b: &mut [u8], m: u32) -> usize {
    let end = 4 + MASK.len() + 3;
    let len = end + digits(m) as usize;
    b[..4].copy_from_slice(&((len - 4) as u32).to_le_bytes());
    b[4..end - 3].copy_from_slice(MASK.as_bytes());
    b[end - 3..end].copy_from_slice(b"=0x");
    for (i, dst) in b[end..len].iter_mut().rev().enumerate() {
        *dst = b"0123456789abcdef"[((m >> (4 * i)) & 15) as usize];
    }
    len
}

enum Action<'w> {
    Open { vendor: &'w str, tags: &'w [(&'w str, &'w str)], payload: u32, cursor: usize },
    Append { planes: &'w [&'w [i32]], pos: usize },
    Finish { cursor: usize },
}

enum Part<'w> {
    External(&'w [u8]),
    Buffer(usize),
}

fn opening<'w>(w: &mut Writer<'_>, vendor: &'w str, tags: &'w [(&'w str, &'w str)], payload: u32, cursor: &mut usize) -> Option<Part<'w>> {
    let p = w.space.points.len();
    loop {
        let i = *cursor;
        *cursor += 1;
        if i == 0 {
            w.prefix();
            return Some(Part::Buffer(46));
        }
        let b = &mut w.space.encoded;
        if i <= p {
            b[..8].fill(255);
            b[8..18].fill(0);
            return Some(Part::Buffer(18));
        }
        let part = match i - p {
            1 => {
                b[0] = 0x84;
                b[1..4].copy_from_slice(&payload.to_be_bytes()[1..]);
                b[4..8].copy_from_slice(&(vendor.len() as u32).to_le_bytes());
                Part::Buffer(8)
            }
            2 => Part::External(vendor.as_bytes()),
            3 => {
                let count = tags.len() as u32 + u32::from(w.f.mask.is_some());
                b[..4].copy_from_slice(&count.to_le_bytes());
                Part::Buffer(4)
            }
            j => {
                let field = (j - 4) / 4;
                if let Some(&(name, value)) = tags.get(field) {
                    match (j - 4) % 4 {
                        0 => {
                            b[..4].copy_from_slice(&((name.len() + 1 + value.len()) as u32).to_le_bytes());
                            Part::Buffer(4)
                        }
                        1 => Part::External(name.as_bytes()),
                        2 => Part::External(b"="),
                        _ => Part::External(value.as_bytes()),
                    }
                } else if field == tags.len() && (j - 4).is_multiple_of(4) {
                    Part::Buffer(mask_field(b, w.f.mask?))
                } else {
                    return None;
                }
            }
        };
        if !matches!(part, Part::External([])) {
            return Some(part);
        }
    }
}

/// Next sink request or the one successful terminal result.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WriteStep<'a, T> {
    /// Write the entire nonempty range, then confirm success.
    Write {
        /// Absolute position from the marker.
        offset: u64,
        /// Exact bytes to write.
        bytes: &'a [u8],
    },
    /// Operation has completed and cannot be stepped further.
    Done(T),
}

enum Ack {
    Prefix,
    Frame,
    Patch,
}

/// A nonempty append dropped before its first step requires explicit recovery.
/// Abandoning any outstanding write permanently poisons the writer.
#[must_use]
pub struct Operation<'w, 'a, T> {
    writer: &'w mut Writer<'a>,
    action: Action<'w>,
    complete: fn(&mut Writer<'a>) -> T,
    waiting: Option<(Ack, u64, usize)>,
    terminal: bool,
}

impl<'w, 'a, T> Operation<'w, 'a, T> {
    fn new(writer: &'w mut Writer<'a>, action: Action<'w>, complete: fn(&mut Writer<'a>) -> T) -> Self {
        Self { writer, action, complete, waiting: None, terminal: false }
    }
    /// Cumulative writer charges including any outstanding write.
    pub fn cost(&self) -> WriteCost {
        self.writer.cost
    }

    /// Start with None. Then supply Some(true) only after a complete write.
    /// Missing or negative acknowledgements fail permanently with I.Write.
    pub fn step(&mut self, reply: Option<bool>) -> Result<WriteStep<'_, T>, Fault> {
        let w = &mut *self.writer;
        if self.terminal {
            return Err(fault("W.State", w.end, 0));
        }
        self.terminal = true;
        if let Some((ack, offset, len)) = self.waiting.take() {
            if reply != Some(true) {
                return Err(fault("I.Write", offset, 0));
            }
            match ack {
                Ack::Prefix => w.end += len as u64,
                Ack::Frame => w.acknowledge_frame(len as u32),
                Ack::Patch => {}
            }
        } else if reply.is_some() {
            return Err(fault("W.State", w.end, 0));
        }

        let request = match &mut self.action {
            Action::Open { vendor, tags, payload, cursor } => opening(w, vendor, tags, *payload, cursor).map(|part| (Ack::Prefix, w.end, part)),
            Action::Append { planes, pos } => {
                let n = (planes[0].len() - *pos).min(B - w.pending);
                if n > 0 {
                    w.ingest(planes, *pos, n)?;
                    *pos += n;
                }
                if w.pending == B {
                    Some(encode(w))
                } else {
                    // Preflight bounded the complete frame count. A partial
                    // transfer never advances the accepted offset.
                    debug_assert_eq!(*pos, planes[0].len());
                    if *pos > 0 {
                        w.samples += *pos as u64;
                        w.refused = None;
                    }
                    None
                }
            }
            Action::Finish { cursor } => {
                if w.pending > 0 {
                    Some(encode(w))
                } else {
                    let patch = w.patch(*cursor);
                    *cursor += 1;
                    patch.map(|(offset, n)| (Ack::Patch, offset, Part::Buffer(n)))
                }
            }
        };
        let Some((ack, offset, part)) = request else {
            return Ok(WriteStep::Done((self.complete)(w)));
        };
        w.state = State::Poisoned;
        let bytes = match part {
            Part::Buffer(n) => &w.space.encoded[..n],
            Part::External(data) => data,
        };
        w.cost.requests += 1;
        w.cost.bytes += bytes.len() as u64;
        w.cost.work += 1 + bytes.len() as u64;
        self.waiting = Some((ack, offset, bytes.len()));
        self.terminal = false;
        Ok(WriteStep::Write { offset, bytes })
    }
}

fn encode(w: &mut Writer<'_>) -> (Ack, u64, Part<'static>) {
    w.cost.work += w.frame_work();
    let n = frame::encode(w.f, &mut w.space, w.frames, w.pending);
    (Ack::Frame, w.end, Part::Buffer(n))
}

impl core::fmt::Debug for Writer<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Writer")
            .field("format", &self.f)
            .field("samples", &self.samples)
            .field("end", &self.end)
            .field("cost", &self.cost)
            .field("poisoned", &self.poisoned())
            .finish_non_exhaustive()
    }
}

impl<T> core::fmt::Debug for Operation<'_, '_, T> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Operation")
            .field("cost", &self.cost())
            .field("waiting", &self.waiting.is_some())
            .field("terminal", &self.terminal)
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn synthetic_total_patch_and_sample_ceiling() {
        const MAX: u64 = (1 << 36) - 1;
        let format = Format { rate: 44100, channels: 1, bits: 20, effort: Effort::Fast, mask: None };
        let limits = WriteLimits { samples: u64::MAX, extent: u64::MAX, requests: u64::MAX, bytes: u64::MAX, work: u64::MAX, metadata: u64::MAX };
        let mut pending = [0; B];
        let mut encoded = [0; 3 * B];
        let mut scratch = [0; B + 32];
        let mut points = [Point::default()];
        let mut w =
            Writer::new(format, limits, WriteSpace { pending: &mut pending, encoded: &mut encoded, scratch: &mut scratch, points: &mut points })
                .unwrap();
        {
            let mut open = w.open(None, &[]).unwrap();
            let mut reply = None;
            while let WriteStep::Write { .. } = open.step(reply).unwrap() {
                reply = Some(true);
            }
        }

        // Exercise only the packed field and admission counter. No matching
        // frame history exists, so this writer must never be finalized.
        for total in [(1 << 32) - 1, 1 << 32, (1 << 32) + 1, MAX - 1, MAX] {
            w.samples = total;
            assert_eq!(w.patch(2), Some((21, 5)));
            let packed = ((19_u64 & 15) << 36) | total;
            assert_eq!(&w.space.encoded[..5], &packed.to_be_bytes()[3..]);
        }
        w.samples = MAX - 1;
        let planes: &[&[i32]] = &[&[17]];
        assert!(matches!(w.append(planes).unwrap().step(None).unwrap(), WriteStep::Done(())));
        assert_eq!(w.samples(), MAX);
        let err = w.append(planes).expect_err("sample ceiling");
        assert_eq!(err.rule, "W.Fit");
        assert_eq!(w.refusal(), Some(WriteLimit::Samples));
        assert_eq!(err.declared, Some(MAX));
        assert_eq!(err.observed, Some(MAX + 1));
        assert_eq!(w.samples(), MAX);
    }
}

#[cfg(test)]
mod placed_frames {
    use super::{Effort, Format, WriteLimits, WriteSpace, WriteStep, Writer, requirements};
    use crate::{Decoder, Limits, Point, prefix42};

    const BLOCK: usize = 4096;

    // Collect sequential output only. Patches address the synthetic prefix,
    // whose total, digest and seek entries cannot describe the absent frames.
    macro_rules! collect {
        ($data:ident, $used:ident, $operation:expr) => {{
            let mut op = $operation.unwrap();
            let mut reply = None;
            while let WriteStep::Write { offset, bytes } = op.step(reply).unwrap() {
                if offset == $used as u64 {
                    $data[$used..$used + bytes.len()].copy_from_slice(bytes);
                    $used += bytes.len();
                }
                reply = Some(true);
            }
        }};
    }

    fn check_run(first: u64, numbers: &[&[u8]], length: usize) {
        let format = Format { channels: 1, bits: 16, rate: 4096, mask: None, effort: Effort::Fast };
        let limits = WriteLimits { samples: u64::MAX, requests: u64::MAX, bytes: u64::MAX, extent: u64::MAX, metadata: u64::MAX, work: u64::MAX };
        let r = requirements(format).unwrap();
        let mut pending = [0; BLOCK];
        let mut encoded = [0; 3 * BLOCK];
        let mut scratch = [0; BLOCK + 32];
        let mut points = [Point::default(); 2];
        let space = WriteSpace {
            pending: &mut pending[..r.pending],
            encoded: &mut encoded[..r.encoded],
            scratch: &mut scratch[..r.scratch],
            points: &mut points,
        };
        let mut writer = Writer::new(format, limits, space).unwrap();
        let mut data = [0u8; 6 * BLOCK];
        let mut used = 0usize;
        collect!(data, used, writer.open(None, &[]));
        let start = used;
        let info = prefix42(&data[..42]).unwrap();
        writer.frames = first;
        writer.samples = first * BLOCK as u64;
        let pcm: [i32; 2 * BLOCK] = core::array::from_fn(|i| i as i32 - 4096);
        let pcm = &pcm[..length * numbers.len()];
        let planes = [pcm];
        collect!(data, used, writer.append(&planes));
        if length < BLOCK {
            assert_eq!(start, used);
            collect!(data, used, writer.finish());
        }
        let data = &data[..used];
        let limits = Limits { metadata_bytes: u64::MAX, metadata_blocks: 100, frame_bytes: 1 << 20, work: u64::MAX };
        let mut decoder = Decoder::new(info, start as u64, data.len() as u64, limits);
        decoder.place_fixed_frame(first);
        let mut decode_space = [0i64; BLOCK * 10];
        let mut out = [0i32; BLOCK];
        for (&number, input) in numbers.iter().zip(pcm.chunks_exact(length)) {
            let frame = &data[decoder.offset() as usize..];
            assert_eq!(&frame[..2], &[0xff, 0xf8]);
            assert_eq!(&frame[4..4 + number.len()], number);
            let decoded = decoder.decode(frame, &mut decode_space, &mut [&mut out]).unwrap();
            assert_eq!(decoded.samples, length);
            assert_eq!(&out[..length], input);
        }
    }

    #[test]
    fn fixed_frame_number_boundaries() {
        // RFC 9639 Table 18. Split the ordinal into six-bit groups from
        // the right and put the remaining high bits in the length prefix.
        check_run(65535, &[&[0xef, 0xbf, 0xbf], &[0xf0, 0x90, 0x80, 0x80]], BLOCK);
        check_run(2097151, &[&[0xf7, 0xbf, 0xbf, 0xbf], &[0xf8, 0x88, 0x80, 0x80, 0x80]], BLOCK);
        check_run((1 << 24) - 1, &[&[0xf8, 0xbf, 0xbf, 0xbf, 0xbf]], BLOCK - 1);
    }
}
