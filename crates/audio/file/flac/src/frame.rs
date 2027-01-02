use crate::{Counter, Fault, Limits, Read, StreamInfo, Subframe, fault, limited, subframe};

/// Blocking behavior of the committed prefix.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Blocking {
    /// No frames decoded.
    Unknown,
    /// Zero flag with unequal bounds, awaiting a second frame number.
    Pending,
    /// Ordinal numbering.
    Fixed,
    /// Sample numbering with unequal bounds and variable flag.
    Variable,
    /// Sample numbering despite zero flag.
    HistoricalVariable,
    /// Sample numbering with fixed nominal block size.
    EqualBoundsVariableFlag,
}

/// Facts about one accepted frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Frame {
    /// Complete frame length in bytes.
    pub bytes: usize,
    /// Samples per channel.
    pub samples: usize,
    /// Bit advances including footer.
    pub work: u64,
    /// Raw channel assignment.
    pub assignment: u8,
    /// Raw blocking strategy bit.
    pub strategy: bool,
    /// Observed blocking behavior after accepting this frame.
    pub blocking: Blocking,
    /// Per-channel coding facts in encoded order, unused entries absent.
    pub subframes: [Option<Subframe>; 8],
}

#[derive(Clone, Copy)]
pub(crate) struct Mark(u64, u8);
impl Mark {
    pub(crate) fn err(self, id: &'static str) -> Fault {
        fault(id, self.0, self.1)
    }
}

pub(crate) struct Bits<'a> {
    data: &'a [u8],
    origin: u64,
    remaining: u64,
    limits: Limits,
    pos: u64,
    work_counter: Counter,
}
impl Bits<'_> {
    pub(crate) fn mark(&self) -> Mark {
        Mark(self.origin + self.pos / 8, (self.pos % 8) as u8)
    }
    fn used(&self) -> usize {
        (self.pos / 8) as usize
    }
    pub(crate) fn get(&mut self, mut width: u8) -> Read<u64> {
        let mut value = 0;
        while width != 0 {
            let m = self.mark();
            let i = self.used();
            if self.pos / 8 >= self.remaining {
                return Err(m.err("X.Truncated"));
            }
            if i >= self.limits.frame_bytes || self.pos >= self.limits.work {
                return Err(limited(m.0, m.1, if i >= self.limits.frame_bytes { Counter::FrameBytes } else { self.work_counter }));
            }
            let byte = *self.data.get(i).ok_or_else(|| m.err("NeedMore"))?;
            let n = width.min(8 - m.1);
            if self.limits.work - self.pos < u64::from(n) {
                return Err(limited(m.0, m.1 + (self.limits.work - self.pos) as u8, self.work_counter));
            }
            let piece = (byte << m.1) >> (8 - n);
            value = (value << n) | u64::from(piece);
            width -= n;
            self.pos += u64::from(n);
        }
        Ok(value)
    }
    pub(crate) fn signed(&mut self, n: u8) -> Read<i64> {
        if n == 0 {
            return Ok(0);
        }
        let v = self.get(n)? as i64;
        Ok((v << (64 - n)) >> (64 - n))
    }
    pub(crate) fn unary(&mut self, max: u64, rule: &'static str) -> Read<u64> {
        let mut count = 0;
        loop {
            let m = self.mark();
            if self.get(1)? == 1 {
                return Ok(count);
            }
            if count == max {
                return Err(m.err(rule));
            }
            count += 1;
        }
    }
    fn number(&mut self, variable: bool) -> Read<u64> {
        let start = self.mark();
        let first = self.get(8)? as u8;
        let n = first.leading_ones();
        if n == 0 {
            return Ok(first as u64);
        }
        if n == 1 || n > 7 || (!variable && n == 7) || first < 194 {
            return Err(start.err("F.NumberCode"));
        }
        let mut value = u64::from(first & (127 >> n));
        for _ in 1..n {
            let m = self.mark();
            let b = self.get(8)?;
            if b >> 6 != 2 {
                return Err(m.err("F.NumberCode"));
            }
            value = (value << 6) | (b & 63);
        }
        let min = [0, 0, 128, 2048, 65536, 1 << 21, 1 << 26, 1 << 31][n as usize];
        if value < min {
            return Err(start.err("F.NumberCode"));
        }
        Ok(value)
    }
    fn checksum(&mut self, header: bool) -> Read<()> {
        let mark = self.mark();
        let end = self.used();
        let (n, poly, rule) = if header { (8, 7u16, "F.HeaderCRC") } else { (16, 0x8005, "F.FrameCRC") };
        let expected = self.get(n)? as u16;
        let mut sum = 0u16;
        for &b in &self.data[..end] {
            sum ^= u16::from(b) << (n - 8);
            for _ in 0..8 {
                let high = sum & (1 << (n - 1)) != 0;
                sum <<= 1;
                if high {
                    sum ^= poly
                }
            }
        }
        if n == 8 {
            sum &= 255
        }
        if sum != expected {
            return Err(mark.err(rule));
        }
        Ok(())
    }
}

struct Header {
    variable: bool,
    assignment: u8,
    number: u64,
    block: u16,
    block_at: Mark,
}
impl Bits<'_> {
    fn header(&mut self, info: StreamInfo, blocking: Blocking) -> Read<Header> {
        if self.remaining == 128 && self.data.starts_with(b"TAG") {
            return Err(Fault { declared: Some(128), ..self.mark().err("N.TrailingTag") });
        }
        if self.remaining == 128 && b"TAG".starts_with(self.data) && self.data.len() < 3 {
            self.get(24)?;
        }
        let first = blocking == Blocking::Unknown;
        let sync = if first { "F.Sync" } else { "F.Trailing" };
        for &expected in &[255, 248] {
            let m = self.mark();
            let n = if expected == 255 { 8 } else { 7 };
            let delta = ((self.get(n)? as u8) << (8 - n)) ^ expected;
            if delta != 0 {
                return Err(if first { fault(sync, m.0, delta.leading_zeros() as u8) } else { fault(sync, self.origin, 0) });
            }
        }
        let variable = self.get(1)? != 0;
        let mut block_at = self.mark();
        let code = self.get(4)? as u8;
        if code == 0 {
            return Err(block_at.err("U.BlockCode"));
        }
        let mut rate_at = self.mark();
        let r = self.get(4)? as usize;
        if r == 15 {
            return Err(rate_at.err("F.RateCode"));
        }
        let channels_at = self.mark();
        let assignment = self.get(4)? as u8;
        if assignment > 10 {
            return Err(channels_at.err("U.Assignment"));
        }
        let channels = if assignment < 8 { assignment + 1 } else { 2 };
        let depth_at = self.mark();
        let depth = [info.bits(), 8, 12, 0, 16, 20, 24, 32][self.get(3)? as usize];
        if depth == 0 {
            return Err(depth_at.err("U.DepthCode"));
        }
        let reserved = self.mark();
        if self.get(1)? != 0 {
            return Err(reserved.err("F.ReservedBit"));
        }
        let number = self.number(variable || blocking == Blocking::HistoricalVariable)?;
        let block = match code {
            1 => 192,
            2..=5 => 144 << code,
            6 | 7 => {
                block_at = self.mark();
                let raw = self.get(if code == 6 { 8 } else { 16 })? as u16;
                raw.checked_add(1).ok_or_else(|| block_at.err("F.Block65536"))?
            }
            _ => 1 << code,
        };
        let rate = if r >= 12 {
            rate_at = self.mark();
            let value = self.get(if r == 12 { 8 } else { 16 })? as u32;
            value * [1000, 1, 10][r - 12]
        } else {
            [info.rate(), 88200, 176400, 192000, 8000, 16000, 22050, 24000, 32000, 44100, 48000, 96000][r]
        };
        self.checksum(true)?;
        if rate != info.rate() {
            return Err(rate_at.err(if rate == 0 { "U.NonAudio" } else { "U.Rate" }).values(info.rate() as u64, rate as u64));
        }
        if channels != info.channels() {
            return Err(channels_at.err(if assignment >= 8 { "F.Stereo" } else { "U.Channels" }).values(info.channels() as u64, channels as u64));
        }
        if depth != info.bits() {
            return Err(depth_at.err("U.Depth").values(info.bits() as u64, depth as u64));
        }
        Ok(Header { variable, assignment, number, block, block_at })
    }
}

/// Sequential reader over a caller-owned stream with known physical extent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Decoder {
    info: StreamInfo,
    offset: u64,
    extent: u64,
    limits: Limits,
    frames: u64,
    samples: u64,
    blocking: Blocking,
    nominal: u16,
    small: u64,
    large: u64,
}

impl Decoder {
    /// Create a reader at the first audio offset, with exclusive end extent.
    pub fn new(info: StreamInfo, audio: u64, extent: u64, limits: Limits) -> Self {
        Self {
            info,
            offset: audio,
            extent,
            limits,
            frames: 0,
            samples: 0,
            blocking: Blocking::Unknown,
            nominal: info.max_block(),
            small: u64::MAX,
            large: 0,
        }
    }
    /// Absolute position expected for the next call.
    pub fn offset(&self) -> u64 {
        self.offset
    }
    /// Number of committed sample frames.
    pub fn samples(&self) -> u64 {
        self.samples
    }
    /// Number of committed FLAC frames.
    pub fn frames(&self) -> u64 {
        self.frames
    }
    /// Observed strategy, retained through completion.
    pub fn blocking(&self) -> Blocking {
        self.blocking
    }

    fn observe(&mut self, h: &Header) -> Read<()> {
        let equal = self.info.min_block() == self.info.max_block();
        let bad = fault("F.Number", self.offset + 4, 0);
        if self.frames == 0 {
            if h.number != 0 {
                return Err(bad);
            }
            self.blocking = match (h.variable, equal) {
                (true, true) => Blocking::EqualBoundsVariableFlag,
                (true, false) => Blocking::Variable,
                (false, true) => Blocking::Fixed,
                (false, false) => {
                    self.nominal = h.block;
                    Blocking::Pending
                }
            };
        } else {
            let variable = matches!(self.blocking, Blocking::Variable | Blocking::EqualBoundsVariableFlag);
            if variable != h.variable {
                return Err(fault("F.Strategy", self.offset + 1, 7));
            }
            if self.blocking == Blocking::Pending {
                self.blocking = if h.number == 1 {
                    Blocking::Fixed
                } else if h.number == self.samples {
                    Blocking::HistoricalVariable
                } else {
                    return Err(bad);
                };
            }
            let expected = if self.blocking == Blocking::Fixed { self.frames } else { self.samples };
            if h.number != expected {
                return Err(bad);
            }
        }
        if h.block > self.info.max_block() {
            return Err(h.block_at.err("F.BlockMax"));
        }
        if self.fixed() && h.block > self.nominal {
            return Err(h.block_at.err("F.FixedSize"));
        }
        Ok(())
    }
    fn fixed(&self) -> bool {
        matches!(self.blocking, Blocking::Fixed | Blocking::EqualBoundsVariableFlag)
    }
    fn account(&mut self, h: &Header, n: u64) -> Read<()> {
        let start = self.offset;
        self.offset += n;
        if self.offset != self.extent {
            if h.block < self.info.min_block() {
                return Err(Fault { observed: Some(self.offset), ..h.block_at.err("F.BlockMin") });
            }
            if self.fixed() && h.block != self.nominal {
                return Err(Fault { observed: Some(self.offset), ..h.block_at.err("F.FixedSize") });
            }
        } else if self.blocking == Blocking::Pending {
            self.blocking = Blocking::Fixed;
        }
        self.samples = self.samples.checked_add(h.block as u64).ok_or(fault("F.Total", start, 0))?;
        self.frames += 1;
        if self.info.total().is_some_and(|t| self.samples > t) {
            return Err(fault("F.Total", start, 0));
        }
        if self.info.min_frame().is_some_and(|lo| n < u64::from(lo)) || self.info.max_frame().is_some_and(|hi| n > u64::from(hi)) {
            return Err(fault("F.FrameBytes", start, 0));
        }
        self.small = self.small.min(n);
        self.large = self.large.max(n);
        Ok(())
    }

    /// Decode one frame from the current offset. A NeedMore fault requires
    /// resupplying the entire frame. On any error only scratch may change.
    /// Supply C * B scratch cells and C writable planes of B samples each.
    /// Each call costs linear time in bits read plus expanded sample count,
    /// with at most 32 predictor terms per expanded sample. Constant and
    /// zero-width coding can expand to a full block even with few input bits.
    pub fn decode(&mut self, bytes: &[u8], scratch: &mut [i64], planes: &mut [&mut [i32]]) -> Read<Frame> {
        let remaining = self.extent.checked_sub(self.offset).ok_or(fault("X.Truncated", self.extent, 0))?;
        let mut input = Bits { data: bytes, origin: self.offset, remaining, limits: self.limits, pos: 0, work_counter: Counter::FrameWork };
        let h = input.header(self.info, self.blocking)?;
        self.body(&mut input, h, scratch, planes)
    }
    fn body(&mut self, input: &mut Bits<'_>, h: Header, scratch: &mut [i64], planes: &mut [&mut [i32]]) -> Read<Frame> {
        let mut next = *self;
        next.observe(&h)?;
        let channels = self.info.channels() as usize;
        let samples = h.block as usize;
        let storage = input.mark().err("B.Storage");
        let count = channels.checked_mul(samples).ok_or(storage)?;
        let work = scratch.get_mut(..count).ok_or(storage)?;
        if planes.len() < channels || planes[..channels].iter().any(|p| p.len() < samples) {
            return Err(storage);
        }
        let mut subframes = [None; 8];
        let mut mark = input.mark();
        for (i, channel) in work.chunks_exact_mut(samples).enumerate() {
            let side = matches!((h.assignment, i), (8 | 10, 1) | (9, 0));
            mark = input.mark();
            subframes[i] =
                Some(subframe::decode(input, channel, self.info.bits() + u8::from(side)).map_err(|err| Fault { channel: Some(i as u8), ..err })?);
        }
        if h.assignment >= 8 {
            let (left, right) = work.split_at_mut(samples);
            for (a, b) in left.iter_mut().zip(right) {
                match h.assignment {
                    8 => *b = *a - *b,
                    9 => *a += *b,
                    _ => {
                        let twice = 2 * *a + (*b & 1);
                        (*a, *b) = ((twice + *b) / 2, (twice - *b) / 2);
                    }
                }
                if !subframe::fits(*a, self.info.bits()) || !subframe::fits(*b, self.info.bits()) {
                    return Err(mark.err("F.ChannelRange"));
                }
            }
        }
        while !input.pos.is_multiple_of(8) {
            let at = input.mark();
            if input.get(1)? != 0 {
                return Err(at.err("F.Pad"));
            }
        }
        input.checksum(false)?;
        let bytes = input.used();
        next.account(&h, bytes as u64)?;
        for (plane, src) in planes.iter_mut().zip(work.chunks_exact(samples)) {
            for (out, x) in plane.iter_mut().zip(src) {
                *out = *x as i32
            }
        }
        *self = next;
        Ok(Frame { bytes, samples, work: input.pos, assignment: h.assignment, strategy: h.variable, blocking: self.blocking, subframes })
    }

    /// Shortest and longest committed frame in bytes, absent before the first frame.
    pub fn observed_frame_bytes(&self) -> Option<(u64, u64)> {
        (self.frames != 0).then_some((self.small, self.large))
    }

    /// Whether a successfully completed stream has any known byte bound
    /// strictly wider than the corresponding observed extremum.
    pub fn bounds_conservative(&self) -> bool {
        self.finish().is_ok()
            && (self.info.min_frame().is_some_and(|n| u64::from(n) < self.small) || self.info.max_frame().is_some_and(|n| u64::from(n) > self.large))
    }

    /// Require physical completion, audio and agreement with the declared total.
    /// Frame byte bounds are checked before each commit. The digest is unchecked.
    pub fn finish(&self) -> Read<()> {
        if self.offset > self.extent || self.frames == 0 {
            return Err(fault("X.Truncated", self.offset.min(self.extent), 0));
        }
        if self.offset != self.extent {
            return Err(fault("F.Trailing", self.offset, 0));
        }
        if self.info.total().is_some_and(|n| n != self.samples) {
            return Err(fault("F.Total", 21, 4));
        }
        Ok(())
    }
}

#[path = "operation.rs"]
pub(crate) mod operation;

#[cfg(test)]
impl Decoder {
    pub(crate) fn place_fixed_frame(&mut self, ordinal: u64) {
        self.frames = ordinal;
        self.samples = ordinal * 4096;
        self.blocking = Blocking::Fixed;
    }
}
