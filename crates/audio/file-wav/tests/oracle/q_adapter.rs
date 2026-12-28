use super::q_fixtures::*;
use super::q_model::*;
use core::ops::Range;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ObservedValue {
    None,
    Number(u64),
    Id(Id),
    Subtype([u8; 16]),
    Range(u64, u64),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    pub reason: &'static str,
    pub at: u64,
    pub id: Option<Id>,
    pub occurrence: Option<u64>,
    pub observed: ObservedValue,
    pub required: ObservedValue,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RawField {
    pub at: u64,
    pub bytes: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ObservedLayout {
    pub representation: Representation,
    pub stored: u16,
    pub valid: u16,
    pub channels: u16,
    pub rate: u32,
    pub stride: u16,
    pub mask: Option<u32>,
    pub positions: Vec<Option<u8>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record {
    pub id: Id,
    pub occurrence: u64,
    pub header: Range<u64>,
    pub inline: Option<(u64, u32)>,
    pub size: Option<(u64, Origin)>,
    pub payload: Option<Range<u64>>,
    pub proved: Option<Range<u64>>,
    pub pad: Option<Range<u64>>,
    pub pad_proved: bool,
    pub pad_value: Option<u8>,
    pub fields: Vec<RawField>,
    pub layout: Option<ObservedLayout>,
    pub extra: Option<Range<u64>>,
    pub opaque: Option<Range<u64>>,
    pub fact: Option<(u64, u32)>,
    pub fact_resolved: Option<u64>,
    pub list_type: Option<(u64, Id)>,
    pub declared_frames: Option<Frames>,
    pub proved_frames: Option<Frames>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TableRecord {
    pub index: u32,
    pub id: (u64, Id),
    pub size: Option<(u64, u64)>,
    pub assigned: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExtendedFields {
    pub form: Option<(u64, u64)>,
    pub data: Option<(u64, u64)>,
    pub count: Option<(u64, u64)>,
    pub reserved: Option<Range<u64>>,
    pub entries: Option<(u64, u32)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InputNeed {
    Bytes(Range<u64>),
    Presence(Range<u64>),
    End(u64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArithmeticKind {
    Address,
    Counter,
    Host,
    Field,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Denial {
    pub dimension: Dimension,
    pub used: u64,
    pub additional: u64,
    pub ceiling: u64,
    pub storage: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    Need(InputNeed),
    Complete,
    Partial,
    Unresolved,
    Cancelled,
    Io,
    PromisedBytes,
    Refused(Denial),
    Arithmetic(ArithmeticKind),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SubmissionError {
    Stale,
    State,
    Reversed,
    WrongWindow(InputNeed),
    Contradiction,
    Arithmetic(ArithmeticKind),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Evidence {
    pub revision: u64,
    pub base: u64,
    pub end: Option<u64>,
    pub family: Option<(u64, Id)>,
    pub inline: Option<(u64, u32)>,
    pub form_type: Option<(u64, Id)>,
    pub size: Option<(u64, Origin)>,
    pub form: Option<Range<u64>>,
    pub covered: Range<u64>,
    pub walked: Range<u64>,
    pub trailer: Option<Range<u64>>,
    pub extended: ExtendedFields,
    pub layout: Option<ObservedLayout>,
    pub audio: Option<Range<u64>>,
    pub proved_audio: Option<Range<u64>>,
    pub declared_frames: Option<Frames>,
    pub proved_frames: Option<Frames>,
    pub stop: u64,
    pub scope: &'static str,
    pub records: Vec<Record>,
    pub entries: Vec<TableRecord>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub evidence: Evidence,
    pub status: Status,
    pub findings: Vec<Finding>,
    pub omitted: u64,
    pub total: u64,
    pub clean: bool,
    pub usage: Meter,
    pub needs: Vec<InputNeed>,
    pub submitted: Vec<Range<u64>>,
    pub confirmed: Vec<Range<u64>>,
    pub input_error: Option<SubmissionError>,
}

impl Snapshot {
    pub fn has(&self, reason: &str) -> bool {
        self.findings.iter().any(|f| f.reason == reason)
    }

    pub fn require(&self, reason: &str) {
        assert!(self.has(reason), "missing {reason}, observed {:?}, status {:?}", self.findings, self.status);
    }

    pub fn forbid(&self, reason: &str) {
        assert!(!self.has(reason), "unexpected {reason}, observed {:?}", self.findings);
    }

    pub fn finding(&self, reason: &str) -> &Finding {
        self.findings.iter().find(|f| f.reason == reason).unwrap_or_else(|| panic!("missing {reason}"))
    }

    pub fn record(&self, id: Id, occurrence: u64) -> &Record {
        self.evidence
            .records
            .iter()
            .find(|r| r.id == id && r.occurrence == occurrence)
            .unwrap_or_else(|| panic!("missing {id:?} occurrence {occurrence}"))
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Source<'a> {
    Dense(&'a Image),
    Sparse(&'a Sparse),
}

impl Source<'_> {
    pub fn base(self) -> u64 {
        match self {
            Self::Dense(f) => f.base,
            Self::Sparse(f) => f.base,
        }
    }

    pub fn end(self) -> u64 {
        match self {
            Self::Dense(f) => f.end(),
            Self::Sparse(f) => f.end,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Interruption {
    Cancel,
    Io,
    Stale,
}

#[derive(Clone, Debug)]
pub struct Plan<'a> {
    pub source: Source<'a>,
    pub revision: u64,
    pub end: Option<u64>,
    pub windows: Option<Vec<Range<u64>>>,
    pub confirmations: Vec<Range<u64>>,
    pub forbidden: Vec<Range<u64>>,
    pub interruption: Option<(u64, Interruption)>,
    pub limits: Meter,
    pub descriptors: usize,
    pub entries: usize,
    pub findings: usize,
}

impl<'a> Plan<'a> {
    pub fn dense(f: &'a Image) -> Self {
        Self {
            source: Source::Dense(f),
            revision: REVISION,
            end: Some(f.end()),
            windows: None,
            confirmations: Vec::new(),
            forbidden: Vec::new(),
            interruption: None,
            limits: Meter::OPEN,
            descriptors: 256,
            entries: 256,
            findings: 256,
        }
    }

    pub fn guarded(f: &'a Image) -> Self {
        let mut p = Self::dense(f);
        p.forbidden.push(f.audio());
        p
    }

    pub fn sparse(f: &'a Sparse) -> Self {
        Self {
            source: Source::Sparse(f),
            revision: REVISION,
            end: Some(f.end),
            windows: None,
            confirmations: Vec::new(),
            forbidden: vec![f.audio.clone()],
            interruption: None,
            limits: Meter::OPEN,
            descriptors: 256,
            entries: 256,
            findings: 256,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AccessFailure {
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
    Arithmetic(ArithmeticKind),
    Refused(Denial),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CursorState {
    pub frame: u64,
    pub required: u64,
    pub pending: u16,
    pub usage: Meter,
}
