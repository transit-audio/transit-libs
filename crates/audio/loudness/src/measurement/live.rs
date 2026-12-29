use super::*;
use core::sync::atomic::{
    AtomicU64,
    Ordering::{Relaxed, SeqCst},
};
use programme::{Cells, Engine};

const BUSY: u64 = 1 << 63;
const INVALID: u64 = 1 << 62;
const ABSENT: u64 = f64::INFINITY.to_bits();

/// One caller-initialized history entry. Only the exclusive producer writes it.
pub struct Word(AtomicU64);
impl Word {
    pub const fn zero() -> Self {
        Self(AtomicU64::new(0))
    }
}

struct Publication {
    run: AtomicU64,
    stamp: AtomicU64,
    source: AtomicU64,
    analysis: AtomicU64,
    cells: [(AtomicU64, AtomicU64); 4],
    full: AtomicU64,
    reached: AtomicU64,
}
impl Publication {
    const fn new(run: u64) -> Self {
        Self {
            run: AtomicU64::new(run),
            stamp: AtomicU64::new(0),
            source: AtomicU64::new(0),
            analysis: AtomicU64::new(0),
            cells: [const { (AtomicU64::new(ABSENT), AtomicU64::new(0)) }; 4],
            full: AtomicU64::new(0),
            reached: AtomicU64::new(0),
        }
    }
    fn key(&self) -> (u64, u64) {
        (self.run.load(SeqCst), self.stamp.load(SeqCst))
    }
    fn publish(&self, d: Diagnostics, cells: &Cells, tick: u64) {
        self.source.store(d.source, SeqCst);
        // Force a reader into the interval where only the new source
        // count is visible. Committing the stamp first must fail here.
        #[cfg(test)]
        assert_eq!(self.capture(self.run.load(SeqCst), |_| {}), Err(Error::Changed));
        self.analysis.store(d.analysis, SeqCst);
        for ((word, end), cell) in self.cells.iter().zip(cells) {
            let (v, k) = cell.unwrap_or((f64::from_bits(ABSENT), 0));
            word.store(v.to_bits(), SeqCst);
            end.store(k, SeqCst);
        }
        #[cfg(test)]
        assert_eq!(self.stamp.load(SeqCst), BUSY);
        self.stamp.store(tick, SeqCst);
    }
    // Committed stamps strictly increase within this lease. A matching pair
    // excludes a concurrent metadata replacement. Only capacity can then
    // change without a new tick. The last check covers that separate read.
    fn capture(&self, run: u64, mut between: impl FnMut(u8)) -> Result<(Diagnostics, Cells)> {
        let key = self.key();
        if key.1 == INVALID {
            return Err(Error::Invalid);
        }
        if key.0 != run || key.1 == BUSY {
            return Err(Error::Changed);
        }
        between(0);
        let mut d =
            Diagnostics { run_id: Some(run), source: self.source.load(SeqCst), analysis: self.analysis.load(SeqCst), ..Diagnostics::default() };
        let cells = core::array::from_fn(|i| {
            let (v, k) = &self.cells[i];
            let bits = v.load(SeqCst);
            let end = k.load(SeqCst);
            (bits != ABSENT).then_some((f64::from_bits(bits), end))
        });
        between(1);
        if self.key() != key {
            return Err(Error::Changed);
        }
        if self.full.load(SeqCst) != 0 {
            d.reached_at = Some(self.reached.load(SeqCst))
        }
        between(2);
        if self.key() != key {
            return Err(Error::Changed);
        }
        Ok((d, cells))
    }
}

pub struct LiveSlot {
    engine: Engine,
    publication: Publication,
    report: Option<Report>,
}
const _: () = assert!(size_of::<LiveSlot>() <= 112 * 1024);
impl LiveSlot {
    pub const fn empty() -> Self {
        Self { engine: Engine::EMPTY, publication: Publication::new(0), report: None }
    }
    fn start(&mut self, run: u64) {
        self.engine = Engine::EMPTY;
        self.engine.life.diag.run_id = Some(run);
        self.publication = Publication::new(run);
        self.report = None;
    }
}

#[derive(Clone, Copy)]
struct Log<'a> {
    plan: Plan<'a>,
    i: &'a [Word],
    r: &'a [Word],
}
impl Log<'_> {
    fn report(self, diagnostics: Diagnostics, cells: Cells, finalized: bool, scratch: &mut [f64]) -> Result<Report> {
        let policy = Policy::CompleteWindows;
        let (i, r) = self.plan.counts(diagnostics.analysis, policy);
        if scratch.len() < i.max(r) as usize {
            return Err(Error::Capacity);
        }
        // The stamp acquire observes all prior appends. Later writes are
        // outside these two prefixes, even while the reader sorts scratch.
        fn copy<'a>(scratch: &'a mut [f64], words: &[Word]) -> &'a mut [f64] {
            let dst = &mut scratch[..words.len()];
            for (x, w) in dst.iter_mut().zip(words) {
                *x = f64::from_bits(w.0.load(Relaxed))
            }
            dst
        }
        Ok(Report {
            definition: self.plan.definition(policy),
            diagnostics,
            finalized,
            integrated: gate::integrated(copy(scratch, &self.i[..i as usize])),
            range: gate::range(copy(scratch, &self.r[..r as usize])),
            cells: cells.map(gate::cell),
        })
    }
}

/// Exact live history for up to 24 hours. Prepare, reset and finish off thread.
/// Supply a fresh run ID across all banks while earlier reports are observable.
/// The host must discard reports for a bank it no longer presents.
///
/// A reader pins the bank until its last use.
/// ```compile_fail,E0499
/// use transit_audio_loudness::measurement::Live;
/// fn reset_too_early(meter: &mut Live<'_>) {
///     let (_, view) = meter.split().unwrap();
///     meter.reset(42);
///     let _ = view.read(&mut []);
/// }
/// ```
pub struct Live<'a> {
    slot: &'a mut LiveSlot,
    history: Log<'a>,
    cap: u64,
}
impl<'a> Live<'a> {
    pub fn requirements(plan: Plan<'_>, cap: u64) -> Result<Requirements> {
        live_support()?;
        if !plan.analysis_rate().is_multiple_of(100) {
            return Err(Error::NotQualified);
        }
        if cap > 86400 * u64::from(plan.rate()) {
            return Err(Error::Capacity);
        }
        let (i, r) = plan.counts(cap, Policy::CompleteWindows);
        requirements::<LiveSlot, Word>(i, r, true)
    }
    pub fn new(plan: Plan<'a>, cap: u64, run_id: u64, slot: &'a mut LiveSlot, i: &'a mut [Word], r: &'a mut [Word]) -> Result<Self> {
        let req = Self::requirements(plan, cap)?;
        if i.len() < req.integrated.count || r.len() < req.range.count {
            return Err(Error::Capacity);
        }
        slot.start(run_id);
        Ok(Self { slot, history: Log { plan, i: &i[..req.integrated.count], r: &r[..req.range.count] }, cap })
    }
    pub fn split(&mut self) -> Result<(Writer<'_>, View<'_>)> {
        self.slot.engine.life.open()?;
        let publication = &self.slot.publication;
        let run = publication.run.load(SeqCst);
        Ok((
            Writer { engine: &mut self.slot.engine, publication, history: self.history, cap: self.cap },
            View { publication, history: self.history, run },
        ))
    }
    pub fn status(&self) -> Status {
        self.slot.engine.life.status
    }
    pub fn diagnostics(&self) -> Diagnostics {
        self.slot.engine.life.diag
    }
    pub fn reset(&mut self, run_id: u64) {
        self.slot.start(run_id)
    }
    pub fn report(&self) -> Result<Report> {
        self.slot.engine.life.report(&self.slot.report)
    }
    pub fn finish(&mut self, scratch: &mut [f64]) -> Result<Report> {
        self.slot.engine.life.open()?;
        if self.status() == Status::Empty {
            return Err(Error::Empty);
        }
        let report = self.history.report(self.diagnostics(), self.slot.engine.cells, true, scratch)?;
        self.slot.report = Some(report);
        self.slot.engine.life.status = Status::Finished;
        Ok(report)
    }
}

/// Single producer. No history traversal, locks, retry or logarithms on push.
pub struct Writer<'a> {
    engine: &'a mut Engine,
    publication: &'a Publication,
    history: Log<'a>,
    cap: u64,
}
impl Writer<'_> {
    pub fn diagnostics(&self) -> Diagnostics {
        self.engine.life.diag
    }
    pub fn push(&mut self, frame: &[f32]) -> Result<Progress> {
        self.engine.life.open()?;
        let p = self.publication;
        if self.engine.life.diag.source == self.cap {
            if self.engine.life.diag.reached_at.is_none() {
                self.engine.life.diag.reached_at = Some(self.cap);
                p.reached.store(self.cap, SeqCst);
                p.full.store(1, SeqCst);
            }
            return Err(Error::Capacity);
        }
        let ev = self.engine.push(self.history.plan, self.cap, frame).inspect_err(|_| p.stamp.store(INVALID, SeqCst))?;
        if ev.progress.tick_closed {
            let tick = ev.progress.analysis / u64::from(self.history.plan.analysis_rate() / 100);
            p.stamp.store(BUSY, SeqCst);
            #[cfg(test)]
            assert_eq!(p.stamp.load(SeqCst), BUSY);
            if let Some(v) = ev.integrated {
                self.history.i[(tick / 10 - 4) as usize].0.store(v.to_bits(), Relaxed)
            }
            if let Some(v) = ev.range {
                self.history.r[(tick / 10 - 30) as usize].0.store(v.to_bits(), Relaxed)
            }
            #[cfg(test)]
            {
                // A premature commit must be detected before metadata can
                // expose counts for a prefix that has not yet been written.
                assert_eq!(p.stamp.load(SeqCst), BUSY);
                if let Some(v) = ev.integrated {
                    assert_eq!(self.history.i[(tick / 10 - 4) as usize].0.load(Relaxed), v.to_bits());
                }
                if let Some(v) = ev.range {
                    assert_eq!(self.history.r[(tick / 10 - 30) as usize].0.load(Relaxed), v.to_bits());
                }
            }
            p.publish(self.diagnostics(), &self.engine.cells, tick);
        }
        Ok(ev.progress)
    }
}

/// Share by reference across readers. Each read needs its own scratch off thread.
pub struct View<'a> {
    publication: &'a Publication,
    history: Log<'a>,
    run: u64,
}
impl View<'_> {
    /// Capture one complete 10 ms tick. On Changed, retry later.
    pub fn read(&self, scratch: &mut [f64]) -> Result<Report> {
        let (diag, cells) = self.publication.capture(self.run, |_| {})?;
        self.history.report(diag, cells, false, scratch)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn publication_order() {
        let mut ps = PlanSlot::empty();
        let layout = Layout::new(1, &[Lane::standard(Role::C).ok()]).unwrap();
        let plan = Plan::prepare(48000, &layout, &mut ps).unwrap();
        let mut bank = LiveSlot::empty();
        let mut i = [const { Word::zero() }; 27];
        let mut r = [Word::zero()];
        let mut live = Live::new(plan, 144000, 99, &mut bank, &mut i, &mut r).unwrap();
        let (mut w, v) = live.split().unwrap();
        for j in 0..144000 {
            w.push(&[if j % 2 == 0 { 1. } else { -1. }]).unwrap();
        }
        let report = v.read(&mut [0.; 27]).unwrap();
        assert_eq!(report.integrated().kept, 27);
        assert_eq!(report.range().kept, 1);
    }
    #[test]
    fn interleavings() {
        for cut in 0..3 {
            let bank = Publication::new(7);
            assert_eq!(
                bank.capture(7, |n| if n == cut {
                    bank.run.store(8, SeqCst)
                }),
                Err(Error::Changed)
            );
            for next in [BUSY, INVALID, 2] {
                let p = Publication::new(7);
                p.stamp.store(1, SeqCst);
                assert_eq!(
                    p.capture(7, |n| if n == cut {
                        p.stamp.store(next, SeqCst)
                    }),
                    Err(Error::Changed)
                );
            }
        }
        let p = Publication::new(7);
        assert_eq!(p.capture(8, |_| {}), Err(Error::Changed));
        p.stamp.store(BUSY, SeqCst);
        assert_eq!(p.capture(7, |_| {}), Err(Error::Changed));
        p.stamp.store(INVALID, SeqCst);
        assert_eq!(p.capture(7, |_| {}), Err(Error::Invalid));
    }
}
