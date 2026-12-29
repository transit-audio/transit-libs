//! Reservation accounting shared by inspection and frame access.

/// Dimensions in reservation precedence order.
/// Numeric discriminants and integer casts are implementation details.
/// Use named variants when configuring limits or querying usage.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(usize)]
#[non_exhaustive]
pub enum Dimension {
    Windows,
    Seeks,
    Travel,
    Extent,
    Chunks,
    Entries,
    Descriptors,
    Metadata,
    Frames,
    Offered,
    Scratch,
    Examined,
    Bypassed,
    Findings,
    Work,
}

// Number of independently configurable dimensions.
const DIMENSIONS: usize = 15;

/// A ceiling for each dimension. Byte dimensions use individual bytes.
/// Frames, windows, seeks, chunks, entries, descriptors and findings use
/// individual records. Work uses the units described on `Usage`.
/// Construct limits with Limits::UNLIMITED and Limits::with.
/// Read individual ceilings with Limits::get.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Limits {
    values: [u64; DIMENSIONS],
}

impl Limits {
    /// All dimensions initially allow the entire unsigned range.
    pub const UNLIMITED: Self = Self { values: [u64::MAX; DIMENSIONS] };

    /// Return a copy with one changed ceiling.
    pub const fn with(mut self, dimension: Dimension, ceiling: u64) -> Self {
        self.values[dimension as usize] = ceiling;
        self
    }

    /// Return a dimension's ceiling.
    pub const fn get(&self, dimension: Dimension) -> u64 {
        self.values[dimension as usize]
    }
}

/// Accumulated charges or peak reservations.
/// Extent is the greatest covered relative exclusive endpoint.
/// Frames, offered bytes and scratch report peak individual reservations.
/// Work counts admitted windows, seeks, inspected or bypassed bytes,
/// chunk headers, table entries, descriptors, record comparisons and
/// findings. Staged frame bytes are charged at consumption only.
/// Read individual charges and peaks with Usage::get.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Usage {
    values: [u64; DIMENSIONS],
}

impl Usage {
    /// Initially no dimension is charged.
    pub const ZERO: Self = Self { values: [0; DIMENSIONS] };

    /// Return the current charge or peak.
    pub const fn get(&self, dimension: Dimension) -> u64 {
        self.values[dimension as usize]
    }
}

/// A refusal leaves the rejected reservation entirely uncharged.
/// `used` is the prior charge. For per-call limits it is zero.
/// `additional` is the additional amount requested.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct Refusal {
    pub dimension: Dimension,
    pub used: u64,
    pub additional: u64,
    pub ceiling: u64,
    pub storage: bool,
}

/// Arithmetic failures distinguish address calculations, counter range,
/// representability in a host slice and representability in a wire field.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum Arithmetic {
    Address,
    Counter,
    Host,
    Field,
}

/// Failures that can occur before a reservation is admitted.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum BudgetError {
    Arithmetic(Arithmetic),
    Refused(Refusal),
}

const ORDER: [Dimension; DIMENSIONS] = [
    Dimension::Windows,
    Dimension::Seeks,
    Dimension::Travel,
    Dimension::Extent,
    Dimension::Chunks,
    Dimension::Entries,
    Dimension::Descriptors,
    Dimension::Metadata,
    Dimension::Frames,
    Dimension::Offered,
    Dimension::Scratch,
    Dimension::Examined,
    Dimension::Bypassed,
    Dimension::Findings,
    Dimension::Work,
];

#[derive(Clone, Copy)]
pub(crate) struct Charge {
    add: [u64; DIMENSIONS],
}

impl Charge {
    pub(crate) const fn new() -> Self {
        Self { add: [0; DIMENSIONS] }
    }

    pub(crate) const fn put(mut self, d: Dimension, n: u64) -> Self {
        self.add[d as usize] = n;
        self
    }
}

pub(crate) fn host(n: u64) -> Result<usize, BudgetError> {
    usize::try_from(n).map_err(|_| BudgetError::Arithmetic(Arithmetic::Host))
}

pub(crate) fn wide(n: usize) -> Result<u64, BudgetError> {
    u64::try_from(n).map_err(|_| BudgetError::Arithmetic(Arithmetic::Host))
}

pub(crate) fn address(a: u64, b: u64) -> Result<u64, BudgetError> {
    a.checked_add(b).ok_or(BudgetError::Arithmetic(Arithmetic::Address))
}

pub(crate) fn product(a: u64, b: u64) -> Result<u64, BudgetError> {
    a.checked_mul(b).ok_or(BudgetError::Arithmetic(Arithmetic::Address))
}

pub(crate) fn reserve(usage: &mut Usage, limits: &Limits, charge: Charge, storage: Option<(Dimension, u64)>) -> Result<(), BudgetError> {
    let mut next = *usage;
    for d in ORDER {
        let i = d as usize;
        let n = charge.add[i];
        if matches!(d, Dimension::Extent | Dimension::Frames | Dimension::Offered | Dimension::Scratch) {
            next.values[i] = usage.values[i].max(n);
        } else {
            next.values[i] = usage.values[i].checked_add(n).ok_or(BudgetError::Arithmetic(Arithmetic::Counter))?;
        }
    }
    for d in ORDER {
        let i = d as usize;
        let n = charge.add[i];
        let peak = matches!(d, Dimension::Frames | Dimension::Offered | Dimension::Scratch);
        let used = if peak { 0 } else { usage.values[i] };
        let additional = if d == Dimension::Extent { n.saturating_sub(used) } else { n };
        let value = if peak { n } else { next.values[i] };
        let ceiling = limits.values[i];
        if value > ceiling {
            return Err(BudgetError::Refused(Refusal { dimension: d, used, additional, ceiling, storage: false }));
        }
        if let Some((kind, capacity)) = storage
            && kind == d
            && value > capacity
        {
            return Err(BudgetError::Refused(Refusal { dimension: d, used, additional, ceiling: capacity, storage: true }));
        }
    }
    *usage = next;
    Ok(())
}
