//! Programme loudness and inter-sample peak estimates from raw binary32 frames in layout order.
//! See [Programme] for offline use. Establish nearest-even rounding, masked
//! exceptions and clear ARM AH on each computing thread. No runtime probing.
//!
//! ```
//! use transit_audio_loudness::measurement::*;
//! let layout = Layout::new(1, &[Some(Lane::standard(Role::C).unwrap())]).unwrap();
//! let mut storage = PlanSlot::empty();
//! let plan = Plan::prepare(48_000, &layout, &mut storage).unwrap();
//! let mut slot = ProgrammeSlot::empty();
//! let mut history = [0.; 1];
//! let mut meter = Programme::new(plan, 19_200, Policy::CompleteWindows,
//!     &mut slot, &mut history, &mut []).unwrap();
//! for _ in 0..19_200 { meter.push(&[0.]).unwrap(); }
//! assert_eq!(meter.finish().unwrap().integrated().reading, Reading::NoSignal);
//! ```
mod gate;
mod peak;
pub use peak::{Peak, PeakDefinition, PeakMethod, PeakPlan, PeakPlanSlot, PeakReport, PeakSlot, PeakValue};
#[cfg(target_has_atomic = "64")]
mod live;
#[cfg(target_has_atomic = "64")]
pub use live::{Live, LiveSlot, View, Word, Writer};

/// Live publication requires native 64-bit loads and stores.
pub const fn live_support() -> Result<()> {
    if cfg!(all(target_has_atomic = "64", any(target_arch = "x86_64", target_arch = "aarch64"))) { Ok(()) } else { Err(Error::UnsupportedTarget) }
}
mod programme;
use core::mem::{align_of, size_of};
pub use programme::{Programme, ProgrammeSlot};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Extent,
    Index,
    Filter,
    Power,
    Window,
    Peak,
    Reading,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Rate,
    NotQualified,
    Width,
    Length,
    MissingLane(usize),
    DuplicateRole(usize),
    DuplicateSpeaker(usize),
    Role,
    Weight,
    Capacity,
    Invalid,
    Empty,
    Finished,
    Pending,
    Nonfinite,
    Overflow(Stage),
    Policy,
    UnsupportedMethod,
    UnsupportedTarget,
    Changed,
}
type Result<T> = core::result::Result<T, Error>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Architecture {
    X64,
    Aarch64,
    Unknown,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Controls {
    UnknownArchitecture,
    Known { nearest: bool, masked: bool, flush_output: bool, input_flag: bool, alternate: bool },
}
/// Decode caller-provided MXCSR or FPCR bits without reading or changing hardware.
pub fn classify_controls(arch: Architecture, word: u64) -> Controls {
    match arch {
        Architecture::Unknown => Controls::UnknownArchitecture,
        Architecture::X64 => Controls::Known {
            nearest: word & 0x6000 == 0,
            masked: word & 0x1f80 == 0x1f80,
            flush_output: word & 0x8000 != 0,
            input_flag: word & 64 != 0,
            alternate: false,
        },
        Architecture::Aarch64 => Controls::Known {
            nearest: word & 0xc00000 == 0,
            masked: word & 0x9f00 == 0,
            flush_output: word & 0x1000000 != 0,
            input_flag: word & 1 != 0,
            alternate: word & 2 != 0,
        },
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    L,
    R,
    C,
    Ls,
    Rs,
    Lfe,
    Speaker(u16),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Geometry {
    ConfirmedRenderedSpeaker,
    Unconfirmed,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lane {
    role: Role,
    bits: u64,
}
impl Lane {
    pub fn standard(role: Role) -> Result<Self> {
        let weight: f64 = match role {
            Role::L | Role::C | Role::R => 1.,
            Role::Ls | Role::Rs => 1.41,
            Role::Lfe => 0.,
            Role::Speaker(_) => return Err(Error::Role),
        };
        Ok(Self { role, bits: weight.to_bits() })
    }
    /// Attest a distinct rendered speaker outside the six conventional roles.
    pub fn speaker(id: u16, geometry: Geometry, weight: f64) -> Result<Self> {
        if id == 0 || geometry != Geometry::ConfirmedRenderedSpeaker {
            return Err(Error::Role);
        }
        let bits = match weight.to_bits() {
            0 | 0x8000000000000000 => 0,
            b @ 0x3fb0000000000000..=0x4030000000000000 => b,
            _ => return Err(Error::Weight),
        };
        Ok(Self { role: Role::Speaker(id), bits })
    }
    pub fn role(self) -> Role {
        self.role
    }
    pub fn weight(self) -> f64 {
        f64::from_bits(self.bits)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    width: u8,
    lanes: [Lane; 16],
}
impl Layout {
    const EMPTY: Self = Self { width: 0, lanes: [Lane { role: Role::Lfe, bits: 0 }; 16] };
    pub fn new(width: u8, lanes: &[Option<Lane>]) -> Result<Self> {
        if !(1..=16).contains(&width) {
            return Err(Error::Width);
        }
        if lanes.len() != usize::from(width) {
            return Err(Error::Length);
        }
        let mut out = Self { width, ..Self::EMPTY };
        for (j, l) in lanes.iter().enumerate() {
            out.lanes[j] = l.ok_or(Error::MissingLane(j))?;
        }
        for (j, l) in out.lanes().iter().enumerate() {
            if out.lanes[..j].iter().any(|p| p.role == l.role) {
                return Err(match l.role {
                    Role::Speaker(_) => Error::DuplicateSpeaker(j),
                    _ => Error::DuplicateRole(j),
                });
            }
        }
        if out.lanes().iter().all(|l| l.bits == 0) {
            return Err(Error::Weight);
        }
        Ok(out)
    }
    pub fn width(&self) -> u8 {
        self.width
    }
    pub fn lanes(&self) -> &[Lane] {
        &self.lanes[..self.width as usize]
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Policy {
    CompleteWindows,
    ZeroInput1500ms,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Definition {
    revision: u8,
    rate: u32,
    layout: Layout,
    policy: Policy,
}
impl Definition {
    pub fn policy(&self) -> Policy {
        self.policy
    }
    pub fn layout(&self) -> &Layout {
        &self.layout
    }
    pub fn rate(&self) -> u32 {
        self.rate
    }
    pub fn analysis_rate(&self) -> u32 {
        self.rate
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Region {
    pub count: usize,
    pub alignment: usize,
    pub element_bytes: usize,
}
impl Region {
    fn of<T>(count: u64) -> Result<Self> {
        if u128::from(count) * size_of::<T>() as u128 > isize::MAX as u128 {
            return Err(Error::Overflow(Stage::Extent));
        }
        Ok(Self { count: count as usize, alignment: align_of::<T>(), element_bytes: size_of::<T>() })
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Requirements {
    pub slot: Region,
    pub integrated: Region,
    pub range: Region,
    pub total_bytes: usize,
    pub alignment: usize,
    pub scratch: Region,
    pub stack_cap: usize,
}
fn requirements<S, H>(i: u64, r: u64, live: bool) -> Result<Requirements> {
    let slot = Region::of::<S>(1)?;
    let integrated = Region::of::<H>(i)?;
    let range = Region::of::<H>(r)?;
    let scratch = Region::of::<f64>(if live { i.max(r) } else { 0 })?;
    let alignment = slot.alignment.max(integrated.alignment);
    let total = (size_of::<S>() as u128).next_multiple_of(integrated.alignment as u128) + (u128::from(i) + u128::from(r)) * size_of::<H>() as u128;
    let total = total.next_multiple_of(alignment as u128);
    if total > isize::MAX as u128 {
        return Err(Error::Overflow(Stage::Extent));
    }
    Ok(Requirements { slot, integrated, range, total_bytes: total as usize, alignment, scratch, stack_cap: if live { 8192 } else { 65536 } })
}
fn admit(rate: u32) -> Result<()> {
    match rate {
        44100 | 48000 => Ok(()),
        44101..=192000 => Err(Error::NotQualified),
        _ => Err(Error::Rate),
    }
}
pub struct PlanSlot {
    rate: u32,
    layout: Layout,
}
impl PlanSlot {
    pub const fn empty() -> Self {
        Self { rate: 0, layout: Layout::EMPTY }
    }
}
#[derive(Clone, Copy)]
pub struct Plan<'a>(&'a PlanSlot);
impl<'a> Plan<'a> {
    pub fn requirements(rate: u32, _layout: &Layout) -> Result<Requirements> {
        admit(rate)?;
        requirements::<PlanSlot, f64>(0, 0, false)
    }
    pub fn prepare(rate: u32, layout: &Layout, slot: &'a mut PlanSlot) -> Result<Self> {
        Self::requirements(rate, layout)?;
        *slot = PlanSlot { rate, layout: *layout };
        Ok(Self(slot))
    }
    pub fn rate(self) -> u32 {
        self.0.rate
    }
    pub fn analysis_rate(self) -> u32 {
        self.rate()
    }
    pub fn lookahead(self) -> u32 {
        0
    }
    pub fn analysis_frames(self, n: u64) -> Result<u64> {
        Ok(n)
    }
    pub fn layout(self) -> &'a Layout {
        &self.0.layout
    }
    pub fn definition(self, policy: Policy) -> Definition {
        Definition { revision: 1, rate: self.rate(), layout: self.0.layout, policy }
    }
    fn counts(self, n: u64, policy: Policy) -> (u64, u64) {
        let hops = n / u64::from(self.analysis_rate() / 10);
        (hops.saturating_sub(3), hops.saturating_sub(if policy == Policy::CompleteWindows { 29 } else { 14 }))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Empty,
    Accumulating,
    Invalid,
    Finished,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fault {
    pub reason: Error,
    pub source: Option<u64>,
    pub lane: Option<usize>,
    pub analysis: Option<u64>,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Diagnostics {
    pub source: u64,
    pub analysis: u64,
    pub fault: Option<Fault>,
    pub run_id: Option<u64>,
    pub reached_at: Option<u64>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Progress {
    pub source: u64,
    pub analysis: u64,
    pub emitted: bool,
    pub tick_closed: bool,
    pub hop_closed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Reading<T> {
    Incomplete,
    NoSignal,
    GatedOut,
    Unavailable(Error),
    Value(T),
}
impl<T: Copy> Reading<T> {
    pub fn value(self) -> Option<T> {
        if let Self::Value(v) = self { Some(v) } else { None }
    }
}
macro_rules! unit {
    ($name:ident) => {
        #[derive(Clone, Copy, Debug, PartialEq)]
        pub struct $name(f64);
        impl $name {
            pub fn get(self) -> f64 {
                self.0
            }
        }
    };
}
unit!(Power);
unit!(Lufs);
unit!(Lu);
unit!(Magnitude);
unit!(InterSamplePeakEstimateDbfs);
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Level {
    pub power: Power,
    pub lufs: Lufs,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cell {
    pub level: Level,
    pub end: u64,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Range {
    pub low: Power,
    pub high: Power,
    pub ranks: [u64; 2],
    pub span: Lu,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Statistic<T> {
    pub candidates: u64,
    pub absolute: u64,
    pub kept: u64,
    pub reading: Reading<T>,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Report {
    definition: Definition,
    finalized: bool,
    diagnostics: Diagnostics,
    integrated: Statistic<Level>,
    range: Statistic<Range>,
    cells: [Reading<Cell>; 4],
}
impl Report {
    pub fn definition(&self) -> &Definition {
        &self.definition
    }
    pub fn is_final(&self) -> bool {
        self.finalized
    }
    pub fn diagnostics(&self) -> Diagnostics {
        self.diagnostics
    }
    pub fn integrated(&self) -> Statistic<Level> {
        self.integrated
    }
    pub fn range(&self) -> Statistic<Range> {
        self.range
    }
    pub fn momentary(&self) -> Reading<Cell> {
        self.cells[0]
    }
    pub fn short_term(&self) -> Reading<Cell> {
        self.cells[1]
    }
    pub fn maximum_momentary(&self) -> Reading<Cell> {
        self.cells[2]
    }
    pub fn maximum_short_term(&self) -> Reading<Cell> {
        self.cells[3]
    }
}

#[derive(Clone, Copy)]
struct Life {
    status: Status,
    diag: Diagnostics,
}
impl Life {
    const EMPTY: Self = Self { status: Status::Empty, diag: Diagnostics { source: 0, analysis: 0, fault: None, run_id: None, reached_at: None } };
    fn open(&self) -> Result<()> {
        match self.status {
            Status::Invalid => Err(Error::Invalid),
            Status::Finished => Err(Error::Finished),
            _ => Ok(()),
        }
    }
    fn fail(&mut self, reason: Error, lane: Option<usize>) -> Error {
        self.status = Status::Invalid;
        self.diag.fault = Some(Fault {
            reason,
            source: Some(self.diag.source),
            analysis: if matches!(reason, Error::Overflow(Stage::Filter | Stage::Power | Stage::Window)) { Some(self.diag.analysis) } else { None },
            lane,
        });
        reason
    }
    fn check(&mut self, width: u8, max: u64, x: &[f32]) -> Result<()> {
        self.open()?;
        if x.len() != width as usize {
            return Err(self.fail(Error::Width, None));
        }
        if let Some(i) = x.iter().position(|a| a.to_bits() & 0x7fffffff >= 0x7f800000) {
            return Err(self.fail(Error::Nonfinite, Some(i)));
        }
        if self.diag.source == u64::MAX {
            return Err(self.fail(Error::Overflow(Stage::Index), None));
        }
        if self.diag.source >= max {
            return Err(self.fail(Error::Capacity, None));
        }
        Ok(())
    }
    fn commit(&mut self, tick: bool, hop: bool) -> Progress {
        self.status = Status::Accumulating;
        // check() excluded u64::MAX and direct rates emit one frame per push.
        self.diag.source = (u128::from(self.diag.source) + 1) as u64;
        self.diag.analysis = (u128::from(self.diag.analysis) + 1) as u64;
        Progress { source: self.diag.source, analysis: self.diag.analysis, emitted: true, tick_closed: tick, hop_closed: hop }
    }
    fn report<T: Copy>(&self, saved: &Option<T>) -> Result<T> {
        match self.status {
            Status::Invalid => Err(Error::Invalid),
            _ => saved.ok_or(Error::Pending),
        }
    }
}
fn sample(x: f32) -> f64 {
    if x.to_bits() & 0x7fffffff < 0x00800000 { 0. } else { f64::from(x) }
}
