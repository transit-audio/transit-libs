//! Incremental inspection with fixed caller-owned record storage.
//!
//! Each submission advances only from the next required position.
//! A known end or explicit contiguous confirmation permits bypass of
//! opaque bytes and audio. Supply readable windows for interpreted fields.
//! A window may overlap earlier positions. Earlier bytes are ignored.
//! Nonzero pad values are recorded when readable at the pad cut point.
//!
//! The scratch reservation is sixteen bytes for the largest individual
//! field. Persistent records, scalar counters and state occupy the
//! inspector itself and the three caller arrays.
//!
//! Processing cut points are individual fields, bypass intervals,
//! descriptor and table admissions, comparisons and individual findings.
//! Refusal stops the walk. No rejected cut point is charged.

use crate::Dimension as D;
use crate::budget::{Charge, address, host, product, reserve, wide};
use crate::*;

const FMT: Id = *b"fmt ";
const DATA: Id = *b"data";
const DS: Id = *b"ds64";
const FACT: Id = *b"fact";
const LIST: Id = *b"LIST";
const ESC: u32 = u32::MAX;
const PCM: [u8; 16] = [1, 0, 0, 0, 0, 0, 16, 0, 128, 0, 0, 170, 0, 56, 155, 113];
const FLOAT: [u8; 16] = [3, 0, 0, 0, 0, 0, 16, 0, 128, 0, 0, 170, 0, 56, 155, 113];

#[derive(Clone, Copy, Eq, PartialEq)]
enum Part {
    Family,
    Outer,
    Type,
    Boundary,
    Id,
    Length,
    DsForm,
    DsData,
    DsCount,
    DsEntries,
    EntryId,
    EntrySize,
    Tag,
    Channels,
    Rate,
    ByteRate,
    Alignment,
    Bits,
    Extension,
    Valid,
    Mask,
    Subtype,
    Fact,
    List,
    Skip,
    Pad,
    Finish,
    End,
    Done,
}

impl Part {
    fn width(self) -> u64 {
        match self {
            Self::Tag | Self::Channels | Self::Alignment | Self::Bits | Self::Extension | Self::Valid => 2,
            Self::DsForm | Self::DsData | Self::DsCount | Self::EntrySize => 8,
            Self::Subtype => 16,
            Self::Pad => 1,
            _ => 4,
        }
    }

    fn scope(self) -> Scope {
        match self {
            Self::Family => Scope::Family,
            Self::Outer => Scope::OuterSize,
            Self::Type => Scope::FormType,
            Self::Boundary | Self::Id | Self::Length => Scope::ChildHeader,
            Self::DsForm | Self::DsData | Self::DsCount | Self::DsEntries | Self::EntryId | Self::EntrySize => Scope::Extended,
            Self::Tag
            | Self::Channels
            | Self::Rate
            | Self::ByteRate
            | Self::Alignment
            | Self::Bits
            | Self::Extension
            | Self::Valid
            | Self::Mask
            | Self::Subtype => Scope::Format,
            Self::Fact => Scope::Fact,
            Self::List => Scope::ListType,
            Self::Skip => Scope::Payload,
            Self::Pad => Scope::Pad,
            Self::Finish => Scope::FinalChecks,
            Self::End => Scope::SourceEnd,
            Self::Done => Scope::Finished,
        }
    }
}

type ResultI<T> = Result<T, Stop>;

impl From<BudgetError> for Stop {
    fn from(value: BudgetError) -> Self {
        match value {
            BudgetError::Arithmetic(a) => Self::Arithmetic(a),
            BudgetError::Refused(r) => Self::Refused(r),
        }
    }
}

fn number(n: impl Into<u64>) -> Value {
    Value::Number(n.into())
}

fn field<T>(at: u64, value: T) -> Field<T> {
    Field { at, value }
}

/// A single inspection. The three mutable slices remain exclusively
/// borrowed until this object is dropped. Input windows are never retained.
pub struct Inspector<'a> {
    report: Report,
    limits: Limits,
    records: &'a mut [Descriptor],
    table: &'a mut [Entry],
    findings: &'a mut [Finding],
    part: Part,
    buf: [u8; 16],
    filled: usize,
    current: Option<usize>,
    first_fmt: Option<usize>,
    first_data: Option<usize>,
    first_fact: Option<usize>,
    ds_seen: bool,
    ds_leading: bool,
    table_valid: bool,
    end_checked: bool,
    frame_checked: bool,
    count_checked: bool,
    fact_checked: bool,
    extended_checked: bool,
    metadata_done: bool,
    skip_to: u64,
    after_skip: Part,
}

impl<'a> Inspector<'a> {
    /// Create an inspector at an absolute byte base. A supplied end
    /// confirms all bytes from base to end. A reversed end is rejected.
    /// Initial arithmetic or storage refusal is represented in the report.
    pub fn new(
        revision: Revision,
        base: u64,
        end: Option<u64>,
        limits: Limits,
        records: &'a mut [Descriptor],
        table: &'a mut [Entry],
        findings: &'a mut [Finding],
    ) -> Result<Self, InputError> {
        if end.is_some_and(|e| e < base) {
            return Err(InputError::Reversed);
        }
        let empty = Span { start: base, end: base };
        let mut this = Self {
            report: Report {
                revision,
                base,
                end,
                family: None,
                inline: None,
                form_type: None,
                size: None,
                form: None,
                covered: Span { start: base, end: end.unwrap_or(base) },
                walked: empty,
                trailer: None,
                extended: Extended::EMPTY,
                layout: None,
                audio: None,
                proved_audio: None,
                declared_frames: None,
                proved_frames: None,
                stop: base,
                scope: Scope::Family,
                status: Status::Need(Need::End(base)),
                descriptors: 0,
                entries: 0,
                retained: 0,
                omitted: 0,
                total: 0,
                usage: Usage::ZERO,
            },
            limits,
            records,
            table,
            findings,
            part: Part::Family,
            buf: [0; 16],
            filled: 0,
            current: None,
            first_fmt: None,
            first_data: None,
            first_fact: None,
            ds_seen: false,
            ds_leading: false,
            table_valid: false,
            end_checked: false,
            frame_checked: false,
            count_checked: false,
            fact_checked: false,
            extended_checked: false,
            metadata_done: false,
            skip_to: base,
            after_skip: Part::Boundary,
        };
        let init = this.charge(Charge::new().put(D::Scratch, 16), None);
        if let Err(e) = init {
            this.halt(e);
        } else {
            this.run(None);
        }
        Ok(this)
    }

    /// Copy all scalar evidence and current progress.
    pub fn report(&self) -> Report {
        self.report
    }

    /// Occupied descriptor slots in physical order. The borrow ends
    /// before another mutable operation on this inspector.
    pub fn descriptors(&self) -> &[Descriptor] {
        &self.records[..self.report.descriptors]
    }

    /// Occupied extended table slots in wire order.
    pub fn entries(&self) -> &[Entry] {
        &self.table[..self.report.entries]
    }

    /// Retained findings in proof order. Destination exhaustion never
    /// changes the inspection path or replaces previously retained items.
    pub fn findings(&self) -> &[Finding] {
        &self.findings[..self.report.retained]
    }

    /// Submit a readable window. A successful return may still indicate
    /// a terminal stop in the returned status. An admitted wrong window
    /// charges one window and one work unit without changing field state.
    pub fn submit(&mut self, window: Window<'_>) -> Result<Status, InputError> {
        self.check(window.revision)?;
        let length = u64::try_from(window.bytes.len()).map_err(|_| InputError::Arithmetic(Arithmetic::Host))?;
        let end = window.at.checked_add(length).ok_or(InputError::Arithmetic(Arithmetic::Address))?;
        if self.report.end.is_some_and(|e| end > e) && length != 0 {
            return Err(InputError::Contradiction);
        }
        if !self.admit() {
            return Ok(self.report.status);
        }
        let need = self.need()?;
        let pos = self.report.stop;
        if window.at > pos || end <= pos {
            return Err(InputError::WrongWindow(need));
        }
        self.report.covered.end = self.report.covered.end.max(end);
        self.refresh();
        self.run(Some(window));
        Ok(self.report.status)
    }

    /// Confirm a contiguous interval without supplying its bytes.
    /// It must touch or overlap the established prefix and extend it.
    /// This cannot satisfy a request for a readable field by itself.
    /// A confirmation is an admitted window for accounting purposes.
    pub fn confirm(&mut self, revision: Revision, span: Span) -> Result<Status, InputError> {
        self.check(revision)?;
        if span.end < span.start {
            return Err(InputError::Reversed);
        }
        if self.report.end.is_some_and(|e| span.end > e) {
            return Err(InputError::Contradiction);
        }
        if !self.admit() {
            return Ok(self.report.status);
        }
        if span.start > self.report.covered.end || span.end <= self.report.covered.end {
            return Err(InputError::WrongWindow(self.need()?));
        }
        self.report.covered.end = span.end;
        self.refresh();
        self.run(None);
        Ok(self.report.status)
    }

    /// Declare the confirmed exclusive storage end. This also promises
    /// contiguous presence up to that end. A contradiction preserves all
    /// previously established facts and leaves the inspection active.
    pub fn declare_end(&mut self, revision: Revision, end: u64) -> Result<Status, InputError> {
        self.check(revision)?;
        if end < self.report.base {
            return Err(InputError::Reversed);
        }
        if end < self.report.covered.end || self.report.end.is_some_and(|e| e != end) {
            return Err(InputError::Contradiction);
        }
        self.report.end = Some(end);
        self.report.covered.end = end;
        self.refresh();
        if let Err(e) = self.check_end() {
            self.halt(e);
        } else {
            self.run(None);
        }
        Ok(self.report.status)
    }

    /// Stop on caller cancellation, preserving all previously charged work.
    pub fn cancel(&mut self, revision: Revision) -> Result<Status, InputError> {
        self.check(revision)?;
        self.halt(Stop::Cancelled);
        Ok(self.report.status)
    }

    /// Report a source read failure at the next required offset.
    /// Previously confirmed presence distinguishes a broken promise.
    pub fn io_failure(&mut self, revision: Revision) -> Result<Status, InputError> {
        self.check(revision)?;
        let stop = if self.report.stop < self.report.covered.end { Stop::PromisedBytes } else { Stop::Io };
        self.halt(stop);
        Ok(self.report.status)
    }

    /// Explicitly select a byte range within the verified data occurrence.
    /// The resulting value contains no source or inspector borrow.
    pub fn select(&self, revision: Revision, occurrence: u64, range: Span) -> Result<Selection, AccessError> {
        Selection::from_report(&self.report, revision, occurrence, range)
    }

    fn check(&self, revision: Revision) -> Result<(), InputError> {
        if revision != self.report.revision {
            return Err(InputError::Stale);
        }
        self.need().map(|_| ())
    }

    fn need(&self) -> Result<Need, InputError> {
        match self.report.status {
            Status::Need(n) => Ok(n),
            _ => Err(InputError::State),
        }
    }

    fn admit(&mut self) -> bool {
        match self.charge(Charge::new().put(D::Windows, 1).put(D::Work, 1), None) {
            Ok(()) => true,
            Err(e) => {
                self.halt(e);
                false
            }
        }
    }

    fn charge(&mut self, c: Charge, storage: Option<(D, u64)>) -> ResultI<()> {
        reserve(&mut self.report.usage, &self.limits, c, storage)?;
        Ok(())
    }

    fn work(&mut self) -> ResultI<()> {
        self.charge(Charge::new().put(D::Work, 1), None)
    }

    fn halt(&mut self, stop: Stop) {
        self.report.status = Status::Stopped(stop);
        self.report.scope = self.part.scope();
        self.refresh();
    }

    fn emit(&mut self, reason: Reason, at: u64, observed: Value, required: Value, context: Option<(Id, u64)>) -> ResultI<()> {
        self.charge(Charge::new().put(D::Findings, 1).put(D::Work, 1), None)?;
        let n = self.report.retained;
        if n < self.findings.len() {
            self.findings[n] = Finding { reason, at, id: context.map(|c| c.0), occurrence: context.map(|c| c.1), observed, required };
            self.report.retained += 1;
        } else {
            self.report.omitted += 1;
        }
        self.report.total = self.report.usage.get(D::Findings);
        Ok(())
    }

    fn issue(&mut self, r: Reason, at: u64, got: Value, want: Value) -> ResultI<()> {
        let context = self.current.map(|i| {
            let d = &self.records[i];
            (d.id, d.occurrence)
        });
        self.emit(r, at, got, want, context)
    }

    fn extended(&self) -> bool {
        matches!(self.report.family.map(|f| f.value), Some(Family::Rf64 | Family::Bw64))
    }

    fn rf(&self) -> bool {
        self.report.family.is_some_and(|f| f.value == Family::Rf64)
    }

    fn refresh(&mut self) {
        self.report.walked.end = self.report.stop;
        if let Some(i) = self.current {
            let d = &mut self.records[i];
            if let Some(p) = d.payload {
                let bound = self.report.form.map_or(p.end, |f| f.end.min(p.end));
                let end = self.report.covered.end.min(bound).max(p.start);
                d.proved = Some(Span { start: p.start, end });
                if let Some(pad) = d.pad {
                    d.pad_proved = self.report.covered.end >= pad.end && self.report.form.is_none_or(|f| f.end >= pad.end);
                }
                if d.id == DATA {
                    if let Some(layout) = self.report.layout {
                        d.declared_frames = Some(Frames::from_bytes(p.end - p.start, layout.stride));
                        d.proved_frames = Some(Frames::from_bytes(end - p.start, layout.stride));
                    }
                    if self.first_data == Some(i) {
                        self.report.audio = Some(p);
                        self.report.proved_audio = d.proved;
                        self.report.declared_frames = d.declared_frames;
                        self.report.proved_frames = d.proved_frames;
                    }
                }
            } else if self.part == Part::Length {
                d.header.end = self.report.stop;
            }
        }
    }

    fn run(&mut self, window: Option<Window<'_>>) {
        if let Err(e) = self.drive(window) {
            self.halt(e);
        }
    }

    fn drive(&mut self, window: Option<Window<'_>>) -> ResultI<()> {
        loop {
            self.report.scope = self.part.scope();
            let pos = self.report.stop;
            match self.part {
                Part::Done => {
                    self.report.status = Status::Complete;
                    return Ok(());
                }
                Part::End => {
                    if self.report.end.is_none() {
                        self.report.status = Status::Need(Need::End(pos));
                        return Ok(());
                    }
                    self.check_end()?;
                    self.part = Part::Done;
                    continue;
                }
                Part::Finish => {
                    self.finish()?;
                    self.part = Part::End;
                    continue;
                }
                Part::Boundary => {
                    self.current = None;
                    if let Some(form) = self.report.form {
                        if pos == form.end {
                            self.part = Part::Finish;
                            continue;
                        }
                        if pos > form.end {
                            return Err(Stop::Unresolved);
                        }
                        let left = form.end - pos;
                        if left < 8 {
                            self.issue(Reason::ShortHeader, pos, number(left), number(8u64))?;
                            return Err(Stop::Unresolved);
                        }
                    } else if !self.extended() || self.report.descriptors != 0 {
                        return Err(Stop::Unresolved);
                    }
                    self.part = Part::Id;
                    continue;
                }
                Part::Skip => {
                    if pos == self.skip_to {
                        self.part = self.after_skip;
                        continue;
                    }
                    let available = self.report.covered.end.min(self.skip_to);
                    if available <= pos {
                        if self.report.end == Some(pos) {
                            return self.truncated();
                        }
                        self.report.status = Status::Need(Need::Presence(Span { start: pos, end: self.skip_to }));
                        return Ok(());
                    }
                    self.visit(available, false)?;
                    continue;
                }
                _ => {}
            }

            if self.part == Part::Pad {
                let i = self.current.ok_or(Stop::Unresolved)?;
                let Some(pad) = self.records[i].pad else {
                    self.part = Part::Boundary;
                    continue;
                };
                if self.report.form.is_some_and(|f| pad.end > f.end) {
                    self.issue(Reason::MissingPad, pos, number(0u64), number(1u64))?;
                    return Err(Stop::Unresolved);
                }
                if self.report.covered.end > pos && !window.is_some_and(|w| w.at <= pos && pos - w.at < w.bytes.len() as u64) {
                    self.visit(pad.end, false)?;
                    self.part = Part::Boundary;
                    continue;
                }
            }

            if self.report.end == Some(pos) {
                return self.truncated();
            }
            let remaining = self.part.width() - self.filled as u64;
            let mut target = address(pos, remaining)?;
            if let Some(e) = self.report.end {
                target = target.min(e);
            }
            let readable = match window {
                Some(w) if w.at <= pos => {
                    let offset = host(pos - w.at)?;
                    if offset < w.bytes.len() { Some((w, offset)) } else { None }
                }
                _ => None,
            };
            let Some((w, offset)) = readable else {
                let span = Span { start: pos, end: target };
                self.report.status = Status::Need(if self.part == Part::Pad { Need::Presence(span) } else { Need::Bytes(span) });
                return Ok(());
            };
            let n = host(target - pos)?.min(w.bytes.len() - offset);
            let end = address(pos, wide(n)?)?;
            self.visit(end, true)?;
            let next = self.filled + n;
            self.buf[self.filled..next].copy_from_slice(&w.bytes[offset..offset + n]);
            self.filled = next;
            if self.filled as u64 == self.part.width() {
                let at = self.report.stop - self.part.width();
                self.filled = 0;
                self.consume(at)?;
                self.refresh();
            }
        }
    }

    fn visit(&mut self, end: u64, examined: bool) -> ResultI<()> {
        let n = end - self.report.stop;
        let d = if examined { D::Examined } else { D::Bypassed };
        self.charge(Charge::new().put(D::Extent, end - self.report.base).put(d, n).put(D::Work, n), None)?;
        self.report.stop = end;
        self.refresh();
        Ok(())
    }

    fn truncated(&mut self) -> ResultI<()> {
        let r = match self.part {
            Part::Family => Reason::TruncatedFamily,
            Part::Outer => Reason::TruncatedFormSize,
            Part::Type => Reason::TruncatedType,
            Part::Id | Part::Length => Reason::TruncatedHeader,
            Part::Pad => Reason::TruncatedPad,
            _ => Reason::TruncatedPayload,
        };
        let pos = self.report.stop;
        let missing = if self.part == Part::Skip { self.skip_to - pos } else { self.part.width() - self.filled as u64 };
        self.issue(r, pos, number(0u64), number(missing))?;
        Err(Stop::Partial)
    }

    fn u16(&self) -> u16 {
        u16::from_le_bytes([self.buf[0], self.buf[1]])
    }

    fn id(&self) -> Id {
        [self.buf[0], self.buf[1], self.buf[2], self.buf[3]]
    }

    fn u32(&self) -> u32 {
        u32::from_le_bytes(self.id())
    }

    fn u64(&self) -> u64 {
        let mut b = [0u8; 8];
        b.copy_from_slice(&self.buf[..8]);
        u64::from_le_bytes(b)
    }

    fn consume(&mut self, at: u64) -> ResultI<()> {
        match self.part {
            Part::Family => {
                let id = self.id();
                let family = match &id {
                    b"RIFF" => Family::Riff,
                    b"RF64" => Family::Rf64,
                    b"BW64" => Family::Bw64,
                    _ => Family::Other(id),
                };
                self.report.family = Some(field(at, family));
                if matches!(family, Family::Other(_)) {
                    self.issue(Reason::Family, at, Value::Id(id), Value::None)?;
                }
                self.part = Part::Outer;
            }
            Part::Outer => {
                let n = self.u32();
                self.report.inline = Some(field(at, n));
                if !self.extended() || n != ESC {
                    self.form_size(u64::from(n), SizeSource::Inline, at)?;
                }
                self.part = Part::Type;
            }
            Part::Type => {
                let id = self.id();
                self.report.form_type = Some(field(at, id));
                if id != *b"WAVE" {
                    self.issue(Reason::FormType, at, Value::Id(id), Value::Id(*b"WAVE"))?;
                }
                if id != *b"WAVE"
                    || self.report.family.is_some_and(|f| matches!(f.value, Family::Other(_)))
                    || self.report.size.is_some_and(|s| s.bytes < 4)
                {
                    return Err(Stop::Unresolved);
                }
                self.part = Part::Boundary;
            }
            Part::Id => self.child_id(at)?,
            Part::Length => self.child_length(at)?,
            Part::DsForm | Part::DsData | Part::DsCount | Part::DsEntries | Part::EntryId | Part::EntrySize => self.ds_field(at)?,
            Part::Tag
            | Part::Channels
            | Part::Rate
            | Part::ByteRate
            | Part::Alignment
            | Part::Bits
            | Part::Extension
            | Part::Valid
            | Part::Mask
            | Part::Subtype => self.format_field(at)?,
            Part::Fact => self.fact(at)?,
            Part::List => {
                let i = self.current.ok_or(Stop::Unresolved)?;
                let id = self.id();
                self.records[i].list_type = Some(field(at, id));
                if id == *b"wavl" {
                    self.issue(Reason::Segmented, at, Value::Id(id), Value::None)?;
                }
                self.tail()?;
            }
            Part::Pad => {
                let i = self.current.ok_or(Stop::Unresolved)?;
                self.records[i].pad_value = Some(self.buf[0]);
                self.records[i].pad_proved = true;
                self.part = Part::Boundary;
            }
            _ => return Err(Stop::Unresolved),
        }
        Ok(())
    }

    fn form_size(&mut self, n: u64, source: SizeSource, at: u64) -> ResultI<()> {
        self.report.size = Some(Size { bytes: n, source, at });
        let endpoint = address(self.report.base, 8).and_then(|start| address(start, n));
        let mut overrun = None;
        let mut trailer_at = None;

        if let Ok(end) = endpoint {
            self.report.form = Some(Span { start: self.report.base, end });

            if self.report.end.is_some_and(|storage| end < storage) {
                trailer_at = Some(end);
            }

            if source == SizeSource::Form64 {
                let i = self.current.ok_or(Stop::Unresolved)?;
                let d = self.records[i];
                let payload = d.payload.ok_or(Stop::Unresolved)?;
                if payload.end > end {
                    let length = d.inline.ok_or(Stop::Unresolved)?;
                    overrun = Some((length.at, payload.end, end));
                }
            }
        }

        if let Some((length_at, payload_end, form_end)) = overrun {
            if trailer_at.is_some_and(|offset| offset <= length_at) {
                self.check_end()?;
            }
            self.issue(Reason::ChildOverrun, length_at, number(payload_end), number(form_end))?;
        }

        if trailer_at.is_some_and(|offset| offset < at) {
            self.check_end()?;
        }

        if n < 4 {
            self.issue(Reason::SmallForm, at, number(n), number(4u64))?;
        }

        if endpoint.is_ok() && trailer_at.is_none_or(|offset| offset <= at) {
            self.check_end()?;
        }

        if source == SizeSource::Inline {
            if self.extended() {
                self.issue(Reason::OuterMarker, at, number(n), number(ESC))?;
            } else if n == u64::from(ESC) && self.report.family.is_some_and(|f| f.value == Family::Riff) {
                self.issue(Reason::RiffFormEscape, at, number(n), Value::None)?;
            }
        }

        endpoint?;

        if trailer_at.is_some_and(|offset| offset > at) {
            self.check_end()?;
        }

        if overrun.is_some() {
            return Err(Stop::Unresolved);
        }

        Ok(())
    }

    fn check_end(&mut self) -> ResultI<()> {
        if self.end_checked {
            return Ok(());
        }
        if let (Some(form), Some(end), Some(size)) = (self.report.form, self.report.end, self.report.size) {
            if form.end > end {
                self.emit(Reason::FormPastEnd, size.at, number(form.end), number(end), None)?;
            } else if form.end < end {
                self.report.trailer = Some(Span { start: form.end, end });
                self.emit(Reason::Trailer, form.end, number(end - form.end), number(0u64), None)?;
            }
            self.end_checked = true;
        }
        Ok(())
    }

    fn child_id(&mut self, at: u64) -> ResultI<()> {
        let id = self.id();
        let mut occurrence = 0u64;
        for i in 0..self.report.descriptors {
            self.work()?;
            if self.records[i].id == id {
                occurrence = occurrence.checked_add(1).ok_or(Stop::Arithmetic(Arithmetic::Counter))?;
            }
        }
        let capacity = wide(self.records.len())?;
        self.charge(Charge::new().put(D::Chunks, 1).put(D::Descriptors, 1).put(D::Work, 2), Some((D::Descriptors, capacity)))?;
        let i = self.report.descriptors;
        self.records[i] = Descriptor { id, occurrence, header: Span { start: at, end: self.report.stop }, ..Descriptor::EMPTY };
        self.report.descriptors += 1;
        self.current = Some(i);
        self.metadata_done = false;
        if self.extended() && i == 0 && id != DS {
            self.issue(Reason::MissingDs64, at, Value::Id(id), Value::Id(DS))?;
            if self.report.form.is_none() {
                return Err(Stop::Unresolved);
            }
        }
        if id == DS && self.extended() {
            if i != 0 {
                self.issue(Reason::LateDs64, at, number(i as u64), number(0u64))?;
            }
            if self.ds_seen {
                self.issue(Reason::RepeatedDs64, at, number(occurrence), number(0u64))?;
            }
            self.ds_seen = true;
            self.ds_leading = i == 0;
        }
        if id == FMT {
            if self.first_fmt.is_some() {
                self.issue(Reason::RepeatedFormat, at, number(occurrence), number(0u64))?;
            } else {
                self.first_fmt = Some(i);
            }
        } else if id == DATA {
            if self.first_data.is_some() {
                self.issue(Reason::RepeatedData, at, number(occurrence), number(0u64))?;
            } else {
                self.first_data = Some(i);
                if self.first_fmt.is_none() {
                    self.issue(Reason::Reversed, at, Value::Id(DATA), Value::Id(FMT))?;
                }
            }
        } else if id == FACT {
            if self.first_fact.is_some() {
                self.issue(Reason::RepeatedFact, at, number(occurrence), number(0u64))?;
            } else {
                self.first_fact = Some(i);
            }
        }
        self.part = Part::Length;
        Ok(())
    }

    fn child_length(&mut self, at: u64) -> ResultI<()> {
        let i = self.current.ok_or(Stop::Unresolved)?;
        let id = self.records[i].id;
        let raw = self.u32();
        self.records[i].inline = Some(field(at, raw));
        self.records[i].header.end = self.report.stop;
        let inline_data = self.extended() && id == DATA && raw != ESC;
        let mut size = Size { bytes: u64::from(raw), source: SizeSource::Inline, at };
        if !self.extended() {
            if raw == ESC {
                self.issue(Reason::RiffChildEscape, at, number(raw), Value::None)?;
            }
        } else if id == DS && i == 0 && raw == ESC {
            self.issue(Reason::Ds64Escape, at, number(raw), Value::None)?;
            return Err(Stop::Unresolved);
        } else if id == DATA {
            if raw == ESC {
                let Some(d) = self.report.extended.data else {
                    self.issue(Reason::UnresolvedSize, at, number(raw), Value::None)?;
                    return Err(Stop::Unresolved);
                };
                size = Size { bytes: d.value, source: SizeSource::Data64, at: d.at };
            }
        } else if raw == ESC {
            size = self.resolve_entry(id, at)?;
        }
        self.records[i].size = Some(size);
        let start = self.report.stop;
        let bounds = address(start, size.bytes).and_then(|end| address(end, size.bytes & 1).map(|padded| (end, padded)));
        if let Ok((end, padded)) = bounds {
            self.records[i].payload = Some(Span { start, end });
            if padded != end {
                self.records[i].pad = Some(Span { start: end, end: padded });
            }
            self.refresh();
        }
        if inline_data
            && let Some(d) = self.report.extended.data
            && d.value != u64::from(raw)
        {
            self.issue(Reason::DataConflict, d.at, number(d.value), number(raw))?;
        }
        let (end, _) = match bounds {
            Ok(bounds) => bounds,
            Err(error) => {
                if inline_data {
                    self.issue(Reason::DataMarker, at, number(raw), number(ESC))?;
                }
                return Err(error.into());
            }
        };
        if let Some(form) = self.report.form
            && end > form.end
        {
            self.issue(Reason::ChildOverrun, size.at, number(end), number(form.end))?;
            if inline_data {
                self.issue(Reason::DataMarker, at, number(raw), number(ESC))?;
            }
            return Err(Stop::Unresolved);
        }
        let n = size.bytes;
        if id == DS && self.extended() && i == 0 {
            if n < 28 {
                self.issue(Reason::ShortDs64, size.at, number(n), number(28u64))?;
                if self.report.form.is_none() && n < 8 {
                    return Err(Stop::Unresolved);
                }
            }
            self.next_if(Part::DsForm)?;
        } else if id == FMT {
            self.records[i].format = Some(Format::EMPTY);
            if n < 16 {
                self.issue(Reason::ShortFormat, size.at, number(n), number(16u64))?;
            }
            if n == 17 {
                self.issue(Reason::PartialExtension, size.at, number(n), number(18u64))?;
            }
            self.next_if(Part::Tag)?;
        } else if id == FACT {
            if n < 4 {
                self.issue(Reason::ShortFact, size.at, number(n), number(4u64))?;
            }
            self.next_if(Part::Fact)?;
        } else if id == DATA {
            let integral = self.report.declared_frames.is_some_and(|frames| frames.remainder == 0);
            if inline_data && integral {
                self.audio_checks()?;
            }
            if inline_data {
                self.issue(Reason::DataMarker, at, number(raw), number(ESC))?;
            }
            if !inline_data || !integral {
                self.audio_checks()?;
            }
            self.skip(end, Part::Pad);
        } else {
            self.opaque(start, end)?;
            if id == LIST && n >= 4 {
                self.part = Part::List;
            } else {
                self.skip(end, Part::Pad);
            }
        }
        Ok(())
    }

    fn resolve_entry(&mut self, id: Id, at: u64) -> ResultI<Size> {
        let mut chosen = None;
        if self.table_valid {
            for j in 0..self.report.entries {
                self.work()?;
                let e = self.table[j];
                if e.id.value == id && e.assigned.is_none() && e.size.is_some() {
                    if chosen.is_some() {
                        self.issue(Reason::AmbiguousSize, at, Value::Id(id), Value::None)?;
                        return Err(Stop::Unresolved);
                    }
                    chosen = Some(j);
                }
            }
        }
        let Some(j) = chosen else {
            self.issue(Reason::UnresolvedSize, at, Value::Id(id), Value::None)?;
            return Err(Stop::Unresolved);
        };
        let e = self.table[j];
        let s = e.size.ok_or(Stop::Unresolved)?;
        let i = self.current.ok_or(Stop::Unresolved)?;
        self.table[j].assigned = Some(self.records[i].header.start);
        Ok(Size { bytes: s.value, source: SizeSource::Table(e.index), at: s.at })
    }

    fn payload(&self) -> ResultI<Span> {
        self.current.and_then(|i| self.records[i].payload).ok_or(Stop::Unresolved)
    }

    fn skip(&mut self, end: u64, next: Part) {
        self.skip_to = end;
        self.after_skip = next;
        self.part = Part::Skip;
    }

    fn opaque(&mut self, start: u64, end: u64) -> ResultI<()> {
        if self.metadata_done {
            return Ok(());
        }
        let i = self.current.ok_or(Stop::Unresolved)?;
        let id = self.records[i].id;
        let empty_metadata = start == end
            && self.records[i].payload == Some(Span { start, end })
            && id != FMT
            && id != FACT
            && id != DATA
            && !(id == DS && self.extended() && i == 0);
        if end > start || empty_metadata {
            self.charge(Charge::new().put(D::Metadata, end - start), None)?;
            self.records[i].opaque = Some(Span { start, end });
            if let Some(fmt) = self.records[i].format.as_mut() {
                fmt.extra = Some(Span { start, end });
            }
            self.metadata_done = true;
        }
        Ok(())
    }

    fn tail(&mut self) -> ResultI<()> {
        let p = self.payload()?;
        self.opaque(self.report.stop, p.end)?;
        self.skip(p.end, Part::Pad);
        Ok(())
    }

    fn next_if(&mut self, next: Part) -> ResultI<()> {
        let p = self.payload()?;
        if p.end - self.report.stop >= next.width() {
            self.part = next;
            Ok(())
        } else {
            self.tail()
        }
    }

    fn ds_field(&mut self, at: u64) -> ResultI<()> {
        let p = self.payload()?;
        match self.part {
            Part::DsForm => {
                let n = self.u64();
                self.report.extended.form = Some(field(at, n));
                if let Some(inline) = self.report.inline {
                    if inline.value == ESC {
                        self.form_size(n, SizeSource::Form64, at)?;
                    } else if u64::from(inline.value) != n {
                        self.issue(Reason::FormConflict, at, number(n), number(inline.value))?;
                    }
                }
                if let Some(form) = self.report.form
                    && p.end > form.end
                {
                    let i = self.current.ok_or(Stop::Unresolved)?;
                    let size = self.records[i].inline.ok_or(Stop::Unresolved)?;
                    self.issue(Reason::ChildOverrun, size.at, number(p.end), number(form.end))?;
                    return Err(Stop::Unresolved);
                }
                self.next_if(Part::DsData)?;
            }
            Part::DsData => {
                self.report.extended.data = Some(field(at, self.u64()));
                if self.rf() {
                    self.next_if(Part::DsCount)?;
                } else if p.end - self.report.stop >= 8 {
                    let end = address(self.report.stop, 8)?;
                    self.report.extended.reserved = Some(Span { start: self.report.stop, end });
                    let next = if p.end - end >= 4 { Part::DsEntries } else { Part::Pad };
                    self.skip(end, next);
                    if next == Part::Pad && end < p.end {
                        self.opaque(end, p.end)?;
                        self.skip(p.end, Part::Pad);
                    }
                } else {
                    self.skip(p.end, Part::Pad);
                }
            }
            Part::DsCount => {
                self.report.extended.count = Some(field(at, self.u64()));
                self.next_if(Part::DsEntries)?;
            }
            Part::DsEntries => {
                let n = self.u32();
                self.report.extended.entries = Some(field(at, n));
                let expected = address(28, product(12, u64::from(n))?)?;
                let actual = p.end - p.start;
                if expected != actual {
                    self.issue(Reason::Ds64Length, at, number(actual), number(expected))?;
                    self.tail()?;
                } else {
                    self.table_valid = true;
                    if n == 0 {
                        self.part = Part::Pad;
                    } else {
                        self.part = Part::EntryId;
                    }
                }
            }
            Part::EntryId => {
                let capacity = wide(self.table.len())?;
                let index = u32::try_from(self.report.entries).map_err(|_| Stop::Arithmetic(Arithmetic::Field))?;
                self.charge(Charge::new().put(D::Entries, 1).put(D::Work, 1), Some((D::Entries, capacity)))?;
                let j = self.report.entries;
                self.table[j] = Entry { index, id: field(at, self.id()), size: None, assigned: None };
                self.report.entries += 1;
                self.part = Part::EntrySize;
            }
            Part::EntrySize => {
                let j = self.report.entries - 1;
                self.table[j].size = Some(field(at, self.u64()));
                self.part = if self.report.stop == p.end { Part::Pad } else { Part::EntryId };
            }
            _ => return Err(Stop::Unresolved),
        }
        Ok(())
    }

    fn format_field(&mut self, at: u64) -> ResultI<()> {
        let i = self.current.ok_or(Stop::Unresolved)?;
        let mut f = self.records[i].format.ok_or(Stop::Unresolved)?;
        let n = self.u16();
        let p = self.payload()?;
        let length = p.end - p.start;
        let next = match self.part {
            Part::Tag => {
                f.tag = Some(field(at, n));
                Some(Part::Channels)
            }
            Part::Channels => {
                f.channels = Some(field(at, n));
                Some(Part::Rate)
            }
            Part::Rate => {
                f.rate = Some(field(at, self.u32()));
                Some(Part::ByteRate)
            }
            Part::ByteRate => {
                f.byte_rate = Some(field(at, self.u32()));
                Some(Part::Alignment)
            }
            Part::Alignment => {
                f.alignment = Some(field(at, n));
                Some(Part::Bits)
            }
            Part::Bits => {
                f.bits = Some(field(at, n));
                Some(Part::Extension)
            }
            Part::Extension => {
                f.extension = Some(field(at, n));
                if f.tag.is_some_and(|t| t.value == 65534) && n >= 2 { Some(Part::Valid) } else { None }
            }
            Part::Valid => {
                f.valid = Some(field(at, n));
                if f.extension.is_some_and(|e| e.value >= 6) { Some(Part::Mask) } else { None }
            }
            Part::Mask => {
                f.mask = Some(field(at, self.u32()));
                if f.extension.is_some_and(|e| e.value >= 22) { Some(Part::Subtype) } else { None }
            }
            Part::Subtype => {
                f.subtype = Some(field(at, self.buf));
                None
            }
            _ => return Err(Stop::Unresolved),
        };
        self.records[i].format = Some(f);
        match self.part {
            Part::Tag => {
                if n == 65534 && length < 40 {
                    let size_at = self.records[i].size.ok_or(Stop::Unresolved)?.at;
                    self.issue(Reason::ShortExtensible, size_at, number(length), number(40u64))?;
                }
                if !matches!(n, 1 | 3 | 65534) {
                    self.issue(Reason::UnsupportedTag, at, number(n), Value::None)?;
                }
                if n == 3 && self.report.family.is_some_and(|v| v.value == Family::Bw64) {
                    self.issue(Reason::Bw64Representation, at, number(n), number(1u64))?;
                }
            }
            Part::Channels if n == 0 => {
                self.issue(Reason::ZeroChannels, at, number(n), number(1u64))?;
            }
            Part::Rate if self.u32() == 0 => {
                self.issue(Reason::ZeroRate, at, number(0u64), number(1u64))?;
            }
            Part::Alignment if n == 0 => {
                self.issue(Reason::ZeroAlignment, at, number(n), number(1u64))?;
            }
            Part::Bits => {
                if n == 0 {
                    self.issue(Reason::ZeroWidth, at, number(n), number(1u64))?;
                }
                if f.tag.is_some_and(|t| t.value != 65534) {
                    self.verify_layout(i)?;
                }
            }
            Part::Extension => {
                if 18 + u64::from(n) > length {
                    self.issue(Reason::ExtensionOverrun, at, number(n), number(length - 18))?;
                }
                if f.tag.is_some_and(|t| t.value == 65534) && n < 22 {
                    self.issue(Reason::ShortExtensibleExtension, at, number(n), number(22u64))?;
                }
            }
            Part::Mask => {
                let mask = self.u32();
                if mask & !0x3ffff != 0 {
                    self.issue(Reason::MaskRange, at, number(mask), number(0x3ffffu64))?;
                }
            }
            Part::Subtype => {
                if self.buf != PCM && self.buf != FLOAT {
                    self.issue(Reason::UnsupportedSubtype, at, Value::Subtype(self.buf), Value::None)?;
                } else {
                    self.verify_layout(i)?;
                    if self.buf == FLOAT && self.report.family.is_some_and(|v| v.value == Family::Bw64) {
                        self.issue(Reason::Bw64Representation, at, Value::Subtype(self.buf), Value::Subtype(PCM))?;
                    }
                }
            }
            _ => {}
        }
        if let Some(part) = next { self.next_if(part) } else { self.tail() }
    }

    fn verify_layout(&mut self, i: usize) -> ResultI<()> {
        let mut f = self.records[i].format.ok_or(Stop::Unresolved)?;
        let tag = f.tag.ok_or(Stop::Unresolved)?.value;
        let ext = tag == 65534;
        let float = tag == 3 || ext && f.subtype.is_some_and(|s| s.value == FLOAT);
        let pcm = tag == 1 || ext && f.subtype.is_some_and(|s| s.value == PCM);
        if !float && !pcm {
            return Ok(());
        }

        let bits = f.bits.ok_or(Stop::Unresolved)?;
        let width = bits.value;
        let supported = if float {
            matches!(width, 32 | 64)
        } else if ext {
            matches!(width, 8 | 16 | 24 | 32)
        } else {
            (1..=32).contains(&width)
        };
        let precision = f.valid.map_or(width, |v| v.value);
        let valid = !ext || if float { precision == width && precision != 0 } else { precision != 0 && precision <= width };

        let channels = f.channels.ok_or(Stop::Unresolved)?.value;
        let rate = f.rate.ok_or(Stop::Unresolved)?.value;
        let alignment = f.alignment.ok_or(Stop::Unresolved)?;
        let byte_rate = f.byte_rate.ok_or(Stop::Unresolved)?;
        let bytes = u64::from(width).div_ceil(8);
        let stride = product(u64::from(channels), bytes)?;
        let expected = product(u64::from(rate), stride)?;

        if supported && valid && channels != 0 && rate != 0 && stride == u64::from(alignment.value) && stride != 0 {
            let representation = if float {
                Representation::Float
            } else if bytes == 1 {
                Representation::UnsignedPcm
            } else {
                Representation::SignedPcm
            };
            let layout = Layout {
                representation,
                stored_bytes: bytes as u8,
                valid_bits: precision,
                channels,
                rate,
                stride: alignment.value,
                mask: f.mask.map(|m| m.value),
            };
            f.layout = Some(layout);
            self.records[i].format = Some(f);
            if self.first_fmt == Some(i) {
                self.report.layout = Some(layout);
                if let Some(j) = self.first_data {
                    let d = &mut self.records[j];
                    if let Some(p) = d.payload {
                        d.declared_frames = Some(Frames::from_bytes(p.end - p.start, layout.stride));
                    }
                    if let Some(p) = d.proved {
                        d.proved_frames = Some(Frames::from_bytes(p.end - p.start, layout.stride));
                    }
                    self.report.declared_frames = d.declared_frames;
                    self.report.proved_frames = d.proved_frames;
                    self.audio_checks()?;
                }
            }
        }

        if supported {
            if expected > u64::from(u32::MAX) {
                self.issue(Reason::ByteRateOverflow, byte_rate.at, number(expected), number(u32::MAX))?;
            } else if expected != u64::from(byte_rate.value) {
                self.issue(Reason::ByteRateMismatch, byte_rate.at, number(byte_rate.value), number(expected))?;
            }
            if stride > u64::from(u16::MAX) {
                self.issue(Reason::AlignmentOverflow, alignment.at, number(stride), number(u16::MAX))?;
            } else if stride != u64::from(alignment.value) {
                self.issue(Reason::AlignmentMismatch, alignment.at, number(alignment.value), number(stride))?;
            }
        } else if width != 0 {
            self.issue(Reason::UnsupportedWidth, bits.at, number(width), Value::None)?;
        }

        if !valid {
            let v = f.valid.ok_or(Stop::Unresolved)?;
            let required = if float { number(width) } else { Value::Range(1, u64::from(width)) };
            self.issue(Reason::InvalidPrecision, v.at, number(v.value), required)?;
        }

        Ok(())
    }

    fn fact(&mut self, at: u64) -> ResultI<()> {
        let i = self.current.ok_or(Stop::Unresolved)?;
        let raw = self.u32();
        self.records[i].fact = Some(field(at, raw));
        let resolved = if raw == ESC { if self.rf() { self.report.extended.count.map(|c| c.value) } else { None } } else { Some(u64::from(raw)) };
        self.records[i].fact_resolved = resolved;
        if resolved.is_none() {
            self.issue(Reason::UnresolvedFact, at, number(raw), Value::None)?;
        }
        if self.first_fact == Some(i) {
            self.audio_checks()?;
        } else if let Some(n) = resolved {
            if let Some(j) = self.first_fact
                && let Some(first) = self.records[j].fact_resolved
                && first != n
            {
                self.issue(Reason::CountConflict, at, number(n), number(first))?;
            }
            if let Some(frames) = self.report.declared_frames
                && frames.remainder == 0
                && frames.complete != n
            {
                self.issue(Reason::FactFrames, at, number(n), number(frames.complete))?;
            }
        }
        self.tail()
    }

    fn audio_checks(&mut self) -> ResultI<()> {
        let fact = self.first_fact.and_then(|i| {
            let d = self.records[i];
            Some((d.fact?, d.fact_resolved?, d.occurrence))
        });
        let ext = self.report.extended.count;
        if !self.count_checked
            && let (Some((_, n, _)), Some(c)) = (fact, ext)
        {
            if c.value != n {
                self.emit(Reason::CountConflict, c.at, number(c.value), number(n), Some((DS, 0)))?;
            }
            self.count_checked = true;
        }
        let Some(frames) = self.report.declared_frames else {
            return Ok(());
        };
        if !self.frame_checked {
            if frames.remainder != 0 {
                let i = self.first_data.ok_or(Stop::Unresolved)?;
                let d = self.records[i];
                let at = d.size.ok_or(Stop::Unresolved)?.at;
                self.emit(Reason::IncompleteFrame, at, number(frames.remainder), number(0u64), Some((DATA, d.occurrence)))?;
            }
            self.frame_checked = true;
        }
        if frames.remainder == 0 {
            if !self.extended_checked
                && let Some(c) = ext
            {
                if c.value != frames.complete {
                    self.emit(Reason::ExtendedFrames, c.at, number(c.value), number(frames.complete), Some((DS, 0)))?;
                }
                self.extended_checked = true;
            }
            if !self.fact_checked
                && let Some((f, n, occurrence)) = fact
            {
                if n != frames.complete {
                    self.emit(Reason::FactFrames, f.at, number(n), number(frames.complete), Some((FACT, occurrence)))?;
                }
                self.fact_checked = true;
            }
        }
        Ok(())
    }

    fn finish(&mut self) -> ResultI<()> {
        self.current = None;
        let at = self.report.stop;
        for j in 0..self.report.entries {
            self.work()?;
            let e = self.table[j];
            if e.assigned.is_none() {
                self.emit(Reason::UnusedEntry, e.id.at, Value::Id(e.id.value), Value::None, Some((e.id.value, u64::from(e.index))))?;
            }
        }
        if self.extended() && !self.ds_seen && self.report.descriptors == 0 {
            self.issue(Reason::MissingDs64, at, Value::None, Value::Id(DS))?;
        }
        if self.first_fmt.is_none() {
            self.issue(Reason::MissingFormat, at, Value::None, Value::Id(FMT))?;
        }
        if self.first_data.is_none() {
            self.issue(Reason::MissingData, at, Value::None, Value::Id(DATA))?;
        }
        if self.first_fact.is_none()
            && let Some(i) = self.first_fmt
        {
            let f = self.records[i].format.unwrap_or(Format::EMPTY);
            if let Some(t) = f.tag {
                let float = t.value == 3 || t.value == 65534 && f.subtype.is_some_and(|s| s.value == FLOAT);
                let non_pcm = t.value != 1 && (t.value != 65534 || f.subtype.is_some_and(|s| s.value != PCM));
                if float || non_pcm {
                    let r = if float { Reason::MissingFloatFact } else { Reason::MissingFact };
                    self.issue(r, at, Value::None, Value::Id(FACT))?;
                }
            }
        }
        Ok(())
    }
}
