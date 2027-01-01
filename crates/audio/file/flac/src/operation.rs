use super::*;
use crate::audio_digest::AudioDigest;
use transit_audio_pcm::SignedWidth;

#[path = "index.rs"]
mod index;
pub use index::*;
#[path = "walk.rs"]
mod walk;
pub use walk::*;
#[path = "cursor.rs"]
mod cursor;
pub use cursor::*;

/// Immutable identity and bounds. Change revision whenever any input changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Source {
    /// Parsed stream declarations.
    pub info: StreamInfo,
    /// First frame offset.
    pub audio: u64,
    /// Exclusive end offset.
    pub extent: u64,
    /// Caller-assigned unique snapshot identifier.
    pub revision: u64,
    /// Metadata and per-frame limits.
    pub limits: Limits,
}
impl Source {
    fn check(self) -> Read<()> {
        if self.audio < 42 || (43..46).contains(&self.audio) {
            return Err(fault("M.Extent", self.audio, 0));
        }
        if self.audio > self.extent {
            return Err(fault("X.Truncated", self.extent, 0));
        }
        if self.audio - 4 > self.limits.metadata_bytes || self.limits.metadata_blocks == 0 {
            return Err(budget(4, if self.audio - 4 > self.limits.metadata_bytes { Counter::MetadataBytes } else { Counter::MetadataBlocks }));
        }
        if self.audio - 42 > u64::from(self.limits.metadata_blocks - 1) * (0xffffff + 4) {
            return Err(budget(42, Counter::MetadataBlocks));
        }
        Ok(())
    }
    fn decoder(self) -> Decoder {
        Decoder::new(self.info, self.audio, self.extent, self.limits)
    }
    fn channels(self) -> usize {
        usize::from(self.info.channels())
    }
    fn block(self) -> usize {
        usize::from(self.info.max_block())
    }
    fn cells(self) -> Read<usize> {
        self.channels().checked_mul(self.block()).ok_or(storage())
    }
    fn cap(self) -> u64 {
        (self.limits.frame_bytes as u64).min(self.limits.work / 8).min(self.info.max_frame().map_or(u64::MAX, u64::from))
    }
    fn hint(self) -> u64 {
        let c = self.channels() as u64;
        let payload = (self.block() as u64 * (c * u64::from(self.info.bits()) + 1)).div_ceil(8);
        self.cap().min(18 + 5 * c + payload)
    }
}

/// Per-operation ceilings. Each attempted frame search candidate consumes one slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Budget {
    /// Read attempts including failures.
    pub requests: u64,
    /// Total requested bytes.
    pub bytes: u64,
    /// Bit advances, counting scan and table bytes at eight bits each.
    pub work: u64,
    /// Candidate limit for midpoint searches.
    pub candidates: u64,
}

/// Cumulative charges including work on abandoned probes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cost {
    /// Issued requests.
    pub requests: u64,
    /// Requests not immediately following the preceding request.
    pub noncontiguous: u64,
    /// Largest issued request.
    pub largest: usize,
    /// Bytes requested.
    pub bytes: u64,
    /// Complete frame decodes.
    pub frames: u64,
    /// Whole or partial decoded samples skipped, per channel.
    pub discarded: u64,
    /// Rejected candidate boundaries.
    pub rejected: u64,
    /// Bit advances including retries.
    pub work: u64,
    /// Candidate starts attempted.
    pub candidates: u64,
    /// Midpoint probes started.
    pub probes: u64,
    /// Requests issued when the first useful sample was staged.
    pub first_requests: Option<u64>,
    /// Bytes requested when the first useful sample was staged.
    pub first_bytes: Option<u64>,
}

/// Pull requests use absolute offsets. Answer with the complete requested slice.
/// Extra bytes are ignored. None after issuance or a short response gives I.Read.
/// S.Changed invalidates all facts. Calling a terminal operation gives S.Closed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step<T> {
    /// Supply a window from the immutable revision.
    Read {
        /// First byte.
        offset: u64,
        /// Required byte count.
        len: usize,
    },
    /// Successful terminal result.
    Done(T),
}

/// Temporary storage. Both sample arrays require channels times maximum block.
/// Expansion is bounded by that product per frame, at most 32 terms per sample.
pub struct Workspace<'a> {
    /// Intermediate reconstruction.
    pub scratch: &'a mut [i64],
    /// Channel-major planes with maximum block stride.
    pub decoded: &'a mut [i32],
    /// Digest packing space, unused except when a digest is present in verification.
    pub packed: &'a mut [u8],
}

fn budget(at: u64, counter: Counter) -> Fault {
    limited(at, 0, counter)
}
fn storage() -> Fault {
    fault("B.Storage", 0, 0)
}
fn unresolved(at: u64) -> Fault {
    fault("B.Unresolved", at, 0)
}

struct Engine<'a> {
    source: Source,
    mem: Workspace<'a>,
    budget: Budget,
    cost: Cost,
    pending: Option<(u64, usize)>,
    end: Option<u64>,
    closed: bool,
}
impl<'a> Engine<'a> {
    fn new(source: Source, mem: Workspace<'a>, budget: Budget) -> Read<Self> {
        source.check()?;
        let n = source.cells()?;
        if mem.scratch.len() < n || mem.decoded.len() < n {
            return Err(storage());
        }
        Ok(Self { source, mem, budget, cost: Cost::default(), pending: None, end: None, closed: false })
    }
    fn left(&self) -> u64 {
        self.budget.work - self.cost.work
    }
    fn receive<'b>(&mut self, rev: u64, bytes: Option<&'b [u8]>) -> Read<Option<(u64, &'b [u8])>> {
        if self.closed {
            return Err(fault("S.Closed", 0, 0));
        }
        self.closed = true;
        if rev != self.source.revision {
            return Err(fault("S.Changed", 0, 0));
        }
        match self.pending.take() {
            Some((at, n)) => Ok(Some((at, bytes.and_then(|b| b.get(..n)).ok_or(fault("I.Read", at, 0))?))),
            None if bytes.is_none() => Ok(None),
            _ => Err(fault("I.Read", 0, 0)),
        }
    }
    fn available(&self, at: u64, old: u64) -> Read<u64> {
        if at >= self.source.extent {
            return Err(fault("X.Truncated", self.source.extent, 0));
        }
        if self.cost.requests == self.budget.requests {
            return Err(budget(at, Counter::Requests));
        }
        let mut cap = self.source.extent - at;
        for (n, counter) in [
            (self.budget.bytes - self.cost.bytes, Counter::Bytes),
            (self.left() / 8, Counter::Work),
            (self.source.limits.frame_bytes as u64, Counter::FrameBytes),
            (self.source.limits.work / 8, Counter::FrameWork),
            (isize::MAX as u64, Counter::AddressSpace),
        ] {
            if n <= old {
                return Err(budget(at, counter));
            }
            cap = cap.min(n);
        }
        Ok(cap)
    }
    fn request<T>(&mut self, at: u64, want: u64) -> Read<Step<T>> {
        let len = want.min(self.available(at, 0)?);
        if len == 0 {
            return Err(unresolved(at));
        }
        let c = &mut self.cost;
        if self.end.is_some_and(|end| end != at) {
            c.noncontiguous += 1
        }
        c.requests += 1;
        c.bytes += len;
        c.largest = c.largest.max(len as usize);
        self.end = Some(at + len);
        self.pending = Some((at, len as usize));
        self.closed = false;
        Ok(Step::Read { offset: at, len: len as usize })
    }
    fn frame_request<T>(&mut self, at: u64, old: usize) -> Read<Step<T>> {
        let n =
            if old == 0 { self.source.hint() } else { (old as u64 * 2).min(self.source.limits.frame_bytes as u64).min(self.source.limits.work / 8) };
        let n = n.min(self.available(at, old as u64)?);
        self.request(at, n)
    }
    fn bits<'b>(&self, at: u64, data: &'b [u8]) -> Bits<'b> {
        let mut limits = self.source.limits;
        limits.work = limits.work.min(self.left());
        Bits {
            data,
            origin: at,
            remaining: self.source.extent - at,
            limits,
            pos: 0,
            work_counter: if self.left() < self.source.limits.work { Counter::Work } else { Counter::FrameWork },
        }
    }
    fn header(&mut self, d: Decoder, data: &[u8]) -> Read<Header> {
        let mut b = self.bits(d.offset, data);
        let r = b.header(d.info, d.blocking);
        self.cost.work += b.pos;
        r
    }
    fn decode(&mut self, d: &mut Decoder, data: &[u8], jump: bool) -> Read<(Point, Frame)> {
        let mut b = self.bits(d.offset, data);
        let mut next = *d;
        let source = self.source;
        let result = (|| {
            let h = b.header(next.info, next.blocking)?;
            if jump {
                if next.blocking == Blocking::Fixed {
                    next.frames = h.number;
                    next.samples = h.number.checked_mul(u64::from(next.nominal)).ok_or(unresolved(next.offset))?;
                } else {
                    next.samples = h.number;
                    // Sample numbering carries no ordinal. Preserve the non-origin
                    // distinction without inferring a fixed block length.
                    if h.number != 0 {
                        next.frames = next.frames.max(1)
                    }
                }
            }
            let point = Point { offset: next.offset, sample: next.samples, block: h.block };
            let mut planes: [&mut [i32]; 8] = core::array::from_fn(|_| &mut [][..]);
            for (plane, chunk) in planes.iter_mut().zip(self.mem.decoded.chunks_exact_mut(source.block())) {
                *plane = chunk;
            }
            let frame = next.body(&mut b, h, self.mem.scratch, &mut planes[..source.channels()])?;
            self.cost.frames += 1;
            *d = next;
            Ok((point, frame))
        })();
        self.cost.work += b.pos;
        result
    }
}
