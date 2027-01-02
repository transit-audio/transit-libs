//! Explicit frame selection and independent cursor state.
//!
//! A request is expressed in original frames. Delivery capacity limits
//! whole frames returned without changing the requested interval.
//! Window input consumed is counted from the required offset, excluding
//! any overlapping prefix. A staged frame precedes the direct span.
//!
//! Failed seeks and rejected reservations preserve position and fragments.
//! An admitted wrong window charges the submission but consumes no bytes.
//! The caller can retry an incomplete request at the reported next frame.

use crate::Dimension as D;
use crate::budget::{Charge, address, host, product, reserve, wide};
use crate::*;

/// Access failures. `ShortStorage` identifies a confirmed exclusive end
/// before bytes required for the request. `Capacity` describes insufficient
/// caller-owned storage in bytes, or zero delivery capacity in frames.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum AccessError {
    Stale,
    Unclean,
    Occurrence,
    Reversed,
    Unproved,
    Misaligned,
    PastEnd,
    BeforeStart,
    WrongFrame { expected: u64 },
    WrongWindow { required: u64 },
    ShortStorage { end: u64, required: u64 },
    Capacity { available: u64, required: u64 },
    Fragment,
    Arithmetic(Arithmetic),
    Refused(Refusal),
}

impl From<BudgetError> for AccessError {
    fn from(value: BudgetError) -> Self {
        match value {
            BudgetError::Arithmetic(a) => Self::Arithmetic(a),
            BudgetError::Refused(r) => Self::Refused(r),
        }
    }
}

/// Immutable capability issued only by a clean inspection.
/// Contains no borrowed source storage.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Selection {
    revision: Revision,
    occurrence: u64,
    origin: u64,
    range: Span,
    first: u64,
    end: u64,
    layout: Layout,
}

impl Selection {
    pub(crate) fn from_report(report: &Report, revision: Revision, occurrence: u64, range: Span) -> Result<Self, AccessError> {
        if revision != report.revision {
            return Err(AccessError::Stale);
        }
        if !report.clean() {
            return Err(AccessError::Unclean);
        }
        if occurrence != 0 {
            return Err(AccessError::Occurrence);
        }
        if range.start > range.end {
            return Err(AccessError::Reversed);
        }
        let audio = report.audio.ok_or(AccessError::Unproved)?;
        let proved = report.proved_audio.ok_or(AccessError::Unproved)?;
        if range.start < audio.start || range.end > audio.end || range.start < proved.start || range.end > proved.end {
            return Err(AccessError::Unproved);
        }
        let layout = report.layout.ok_or(AccessError::Unclean)?;
        let s = u64::from(layout.stride);
        if s == 0 {
            return Err(AccessError::Unclean);
        }
        let low = range.start - audio.start;
        let high = range.end - audio.start;
        if !low.is_multiple_of(s) || !high.is_multiple_of(s) {
            return Err(AccessError::Misaligned);
        }
        Ok(Self { revision, occurrence, origin: audio.start, range, first: low / s, end: high / s, layout })
    }

    /// Bound source revision.
    pub const fn revision(&self) -> Revision {
        self.revision
    }

    /// Zero-based data occurrence.
    pub const fn occurrence(&self) -> u64 {
        self.occurrence
    }

    /// Original audio payload byte offset.
    pub const fn origin(&self) -> u64 {
        self.origin
    }

    /// Selected absolute byte interval.
    pub const fn range(&self) -> Span {
        self.range
    }

    /// First selected original frame.
    pub const fn first(&self) -> u64 {
        self.first
    }

    /// Exclusive selected original frame endpoint.
    pub const fn end(&self) -> u64 {
        self.end
    }

    /// Verified encoded frame layout.
    pub const fn layout(&self) -> Layout {
        self.layout
    }

    /// Create an independent cursor at the selected start.
    /// Scratch can be empty for direct-only access. At most one stride
    /// is borrowed for staging. An insufficient buffer prevents fragment
    /// consumption while leaving direct whole-frame delivery available.
    pub fn cursor<'s>(&self, revision: Revision, scratch: &'s mut [u8], limits: Limits) -> Result<Cursor<'s>, AccessError> {
        if revision != self.revision {
            return Err(AccessError::Stale);
        }
        let n = scratch.len().min(usize::from(self.layout.stride));
        let mut usage = Usage::ZERO;
        reserve(&mut usage, &limits, Charge::new().put(D::Scratch, wide(n)?), None)?;
        Ok(Cursor { selection: *self, scratch: &mut scratch[..n], pending: 0, frame: self.first, required: self.range.start, usage, limits })
    }
}

/// Current original frame and next unread byte.
/// `pending` counts staged bytes belonging to `frame`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct Position {
    pub frame: u64,
    pub required: u64,
    pub pending: u16,
}

/// Request for an exact original frame interval.
/// `capacity` is the maximum whole frames deliverable this call.
/// `confirmed_end` is optional independent evidence of short storage.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Request {
    pub start: u64,
    pub count: u64,
    pub capacity: u64,
    pub confirmed_end: Option<u64>,
}

/// Reason a successful delivery returned at its cut point.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DeliveryState {
    Complete,
    Capacity,
    Need(Span),
    Scratch { available: u64, required: u64 },
}

/// One delivery in original order. `staged` borrows cursor scratch until
/// its last use. `direct` borrows only the submitted input window.
/// Both contain whole frames exclusively. An empty slice has no samples.
/// `consumed` excludes any prefix before the required input offset.
#[derive(Debug)]
#[non_exhaustive]
pub struct Delivery<'s, 'w> {
    pub staged: &'s [u8],
    pub direct: &'w [u8],
    pub consumed: u64,
    /// Complete frames delivered by this call across both spans.
    pub delivered: u64,
    pub next: Position,
    pub state: DeliveryState,
}

/// Independent cursor. Its scratch borrow lasts for the cursor lifetime.
/// No input window reference is stored in this object.
pub struct Cursor<'s> {
    selection: Selection,
    scratch: &'s mut [u8],
    pending: usize,
    frame: u64,
    required: u64,
    usage: Usage,
    limits: Limits,
}

impl<'s> Cursor<'s> {
    /// Bound immutable selection.
    pub const fn selection(&self) -> Selection {
        self.selection
    }

    /// Current frame, pending byte count and absolute input requirement.
    pub fn position(&self) -> Position {
        Position { frame: self.frame, required: self.required, pending: self.pending as u16 }
    }

    /// Charges since construction or the last explicit batch reset.
    pub const fn usage(&self) -> Usage {
        self.usage
    }

    /// Start a fresh batch at a verified whole-frame position.
    /// Failure preserves the current batch and cursor. Scratch occupancy
    /// is reserved again against the new limits.
    pub fn begin_batch(&mut self, revision: Revision, limits: Limits) -> Result<(), AccessError> {
        self.identity(revision)?;
        if self.pending != 0 {
            return Err(AccessError::Fragment);
        }
        let mut usage = Usage::ZERO;
        reserve(&mut usage, &limits, Charge::new().put(D::Scratch, wide(self.scratch.len())?), None)?;
        self.limits = limits;
        self.usage = usage;
        Ok(())
    }

    /// Seek to an original frame, including the exclusive selected end.
    /// Travel is the unsigned byte distance from the next unread offset.
    /// Success clears any pending fragment and charges even a zero move.
    /// Any error leaves the fragment, position and charges unchanged.
    pub fn seek(&mut self, revision: Revision, frame: u64) -> Result<Position, AccessError> {
        self.identity(revision)?;
        self.check_frame(frame)?;
        let target = self.offset(frame)?;
        let travel = self.required.abs_diff(target);
        reserve(&mut self.usage, &self.limits, Charge::new().put(D::Seeks, 1).put(D::Travel, travel).put(D::Work, 1), None)?;
        self.frame = frame;
        self.required = target;
        self.pending = 0;
        Ok(self.position())
    }

    /// Deliver whole encoded frames with optional single-frame staging.
    /// A request crossing the selected end is rejected in full.
    /// Short input returns an explicit next span. An empty request needs
    /// no source bytes. The returned staged frame precedes direct frames.
    /// A submitted window is charged before byte processing. Refusing the
    /// byte reservation retains that window charge and consumes no bytes.
    pub fn read<'c, 'w>(&'c mut self, window: Window<'w>, request: Request) -> Result<Delivery<'c, 'w>, AccessError> {
        self.identity(window.revision)?;
        self.check_frame(request.start)?;
        if request.start != self.frame {
            return Err(AccessError::WrongFrame { expected: self.frame });
        }
        if request.count != 0 && request.capacity == 0 {
            return Err(AccessError::Capacity { available: 0, required: 1 });
        }
        let end_frame = address(request.start, request.count)?;
        if end_frame > self.selection.end {
            return Err(AccessError::PastEnd);
        }
        let offered = wide(window.bytes.len())?;
        let window_end = address(window.at, offered)?;
        let target = self.offset(end_frame)?;
        let limit_frames = request.count.min(request.capacity);
        let limit_end = self.offset(address(self.frame, limit_frames)?)?;
        let stride = u64::from(self.selection.layout.stride);
        let scratch_len = wide(self.scratch.len())?;
        let pending = wide(self.pending)?;
        let start = self.required;
        reserve(
            &mut self.usage,
            &self.limits,
            Charge::new().put(D::Windows, 1).put(D::Frames, request.count).put(D::Offered, offered).put(D::Scratch, scratch_len).put(D::Work, 1),
            None,
        )?;
        if request.count == 0 {
            return Ok(Delivery {
                staged: &[],
                direct: &window.bytes[..0],
                consumed: 0,
                delivered: 0,
                next: self.position(),
                state: DeliveryState::Complete,
            });
        }
        if let Some(end) = request.confirmed_end
            && end < target
        {
            return Err(AccessError::ShortStorage { end, required: target });
        }
        if window.at > start || window_end < start {
            return Err(AccessError::WrongWindow { required: start });
        }
        let offset = host(start - window.at)?;
        let available = window_end.min(limit_end) - start;
        let mut consumed = 0u64;
        let mut delivered = 0u64;
        let mut stage_copy = 0u64;
        let mut stage_complete = false;
        let mut next_pending = pending;
        let mut direct_count = 0u64;
        let mut blocked = false;
        if pending != 0 {
            let needed = stride - pending;
            stage_copy = needed.min(available);
            consumed = stage_copy;
            next_pending = pending + stage_copy;
            if next_pending == stride {
                stage_complete = true;
                next_pending = 0;
                delivered = 1;
            }
        }
        if next_pending == 0 && delivered < limit_frames {
            let left = available - consumed;
            let complete = (left / stride).min(limit_frames - delivered);
            direct_count = product(complete, stride)?;
            consumed = address(consumed, direct_count)?;
            delivered = address(delivered, complete)?;
            let tail = available - consumed;
            if tail != 0 && delivered < limit_frames && !stage_complete {
                if scratch_len < stride {
                    blocked = true;
                } else {
                    next_pending = tail;
                    consumed = address(consumed, tail)?;
                }
            }
        }
        if blocked && consumed == 0 {
            return Err(AccessError::Capacity { available: scratch_len, required: stride });
        }
        let next_frame = address(self.frame, delivered)?;
        let next_required = address(start, consumed)?;
        let direct_start = offset.checked_add(host(stage_copy)?).ok_or(AccessError::Arithmetic(Arithmetic::Host))?;
        let direct_end = direct_start.checked_add(host(direct_count)?).ok_or(AccessError::Arithmetic(Arithmetic::Host))?;
        let consumed_end = offset.checked_add(host(consumed)?).ok_or(AccessError::Arithmetic(Arithmetic::Host))?;
        let next_pending_host = host(next_pending)?;
        let stage_end = self.pending.checked_add(host(stage_copy)?).ok_or(AccessError::Arithmetic(Arithmetic::Host))?;
        let next_state = if delivered == request.count {
            DeliveryState::Complete
        } else if delivered == request.capacity {
            DeliveryState::Capacity
        } else if blocked {
            DeliveryState::Scratch { available: scratch_len, required: stride }
        } else {
            let frame_end = self.offset(address(next_frame, 1)?)?;
            DeliveryState::Need(Span { start: next_required, end: frame_end })
        };
        reserve(&mut self.usage, &self.limits, Charge::new().put(D::Examined, consumed).put(D::Work, consumed), None)?;
        if stage_copy != 0 {
            self.scratch[self.pending..stage_end].copy_from_slice(&window.bytes[offset..direct_start]);
        }
        if pending == 0 && next_pending != 0 {
            self.scratch[..next_pending_host].copy_from_slice(&window.bytes[direct_end..consumed_end]);
        }
        self.frame = next_frame;
        self.required = next_required;
        self.pending = next_pending_host;
        let next = self.position();
        let staged = if stage_complete { &self.scratch[..usize::from(self.selection.layout.stride)] } else { &self.scratch[..0] };
        Ok(Delivery { staged, direct: &window.bytes[direct_start..direct_end], consumed, delivered, next, state: next_state })
    }

    fn identity(&self, revision: Revision) -> Result<(), AccessError> {
        if revision != self.selection.revision { Err(AccessError::Stale) } else { Ok(()) }
    }

    fn check_frame(&self, frame: u64) -> Result<(), AccessError> {
        if frame < self.selection.first {
            Err(AccessError::BeforeStart)
        } else if frame > self.selection.end {
            Err(AccessError::PastEnd)
        } else {
            Ok(())
        }
    }

    fn offset(&self, frame: u64) -> Result<u64, AccessError> {
        Ok(address(self.selection.origin, product(frame, u64::from(self.selection.layout.stride))?)?)
    }
}
