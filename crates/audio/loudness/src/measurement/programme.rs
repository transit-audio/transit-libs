use super::*;

// Frozen shelf then high pass. Numerator followed by denominator, including a0.
const K: [[f64; 12]; 2] = [
    [
        f64::from_bits(0x3ff87e2b3b48a3e3),
        f64::from_bits(0xc00535635347065d),
        f64::from_bits(0x3ff2b4c5263d33df),
        f64::from_bits(0x3ff0000000000000),
        f64::from_bits(0xbffa9e9a8b268439),
        f64::from_bits(0x3fe6cd888c3c9e7f),
        f64::from_bits(0x3feffc6565ac47a1),
        f64::from_bits(0xbffffc6565ac47a1),
        f64::from_bits(0x3feffc6565ac47a1),
        f64::from_bits(0x3ff0000000000000),
        f64::from_bits(0xbfffd3a3969ed2fa),
        f64::from_bits(0x3fefa784c0e7a531),
    ],
    [
        f64::from_bits(0x3ff88fdf15b33df7),
        f64::from_bits(0xc005889803022552),
        f64::from_bits(0x3ff32c9df0a5fdf9),
        f64::from_bits(0x3ff0000000000000),
        f64::from_bits(0xbffb0cf0c24e59d0),
        f64::from_bits(0x3fe7707b85469635),
        f64::from_bits(0x3ff0000000000000),
        f64::from_bits(0xc000000000000000),
        f64::from_bits(0x3ff0000000000000),
        f64::from_bits(0x3ff0000000000000),
        f64::from_bits(0xbfffd73bffffffec),
        f64::from_bits(0x3fefaeabfffffff8),
    ],
];
type States = [[[f64; 2]; 2]; 16];
fn clamp(x: f64) -> f64 {
    if x.to_bits() & 0x7fffffffffffffff < 0x2d30000000000000 { 0. } else { x }
}
fn power(plan: Plan<'_>, states: &mut States, frame: &[f32]) -> core::result::Result<f64, (Stage, usize)> {
    let mut sum = 0.;
    let coefficients = &K[usize::from(plan.rate() == 48000)];
    for (i, l) in plan.layout().lanes().iter().enumerate() {
        if l.bits == 0 {
            continue;
        }
        let mut x = sample(frame[i]);
        for (z, c) in states[i].iter_mut().zip(coefficients.as_chunks::<6>().0) {
            let y = c[0] * x + z[0];
            let p = (c[1] * x + z[1]) - c[4] * y;
            let q = c[2] * x - c[5] * y;
            // An infinite or NaN intermediate cannot become finite through these operations.
            if !(y.is_finite() && p.is_finite() && q.is_finite()) {
                return Err((Stage::Filter, i));
            }
            *z = [clamp(p), clamp(q)];
            x = y;
        }
        sum += (x * x) * l.weight();
        if !sum.is_finite() {
            return Err((Stage::Power, i));
        }
    }
    Ok(sum)
}

pub(super) type Cells = [Option<(f64, u64)>; 4];
pub(super) struct Engine {
    pub life: Life,
    states: States,
    ticks: [f64; 300],
    steps: [f64; 4],
    tick_sum: f64,
    step_sum: f64,
    pub cells: Cells,
}
pub(super) struct Event {
    pub progress: Progress,
    pub integrated: Option<f64>,
    pub range: Option<f64>,
}
fn mean(ring: &[f64], count: u64, n: usize, size: u64) -> f64 {
    let start = ((count - n as u64) % ring.len() as u64) as usize;
    let mut sum = 0.;
    for j in 0..n {
        sum += ring[(start + j) % ring.len()]
    }
    sum / (size * n as u64) as f64
}
impl Engine {
    pub const EMPTY: Self =
        Self { life: Life::EMPTY, states: [[[0.; 2]; 2]; 16], ticks: [0.; 300], steps: [0.; 4], tick_sum: 0., step_sum: 0., cells: [None; 4] };
    pub fn push(&mut self, plan: Plan<'_>, cap: u64, x: &[f32]) -> Result<Event> {
        self.life.check(plan.layout().width(), cap, x)?;
        let v = power(plan, &mut self.states, x).map_err(|(s, i)| self.life.fail(Error::Overflow(s), Some(i)))?;
        self.tick_sum += v;
        self.step_sum += v;
        if !self.tick_sum.is_finite() || !self.step_sum.is_finite() {
            return Err(self.life.fail(Error::Overflow(Stage::Window), None));
        }
        let end = (u128::from(self.life.diag.analysis) + 1) as u64;
        let t = u64::from(plan.rate() / 100);
        let tick = end.is_multiple_of(t);
        let hop = end.is_multiple_of(10 * t);
        let mut integrated = None;
        let mut range = None;
        if tick {
            let ticks = end / t;
            self.ticks[((ticks - 1) % 300) as usize] = core::mem::take(&mut self.tick_sum);
            for (j, n) in [40, 300].into_iter().enumerate() {
                if ticks >= n as u64 {
                    let p = mean(&self.ticks, ticks, n, t);
                    self.cells[j] = Some((p, end));
                    if self.cells[j + 2].is_none_or(|(best, _)| p > best) {
                        self.cells[j + 2] = self.cells[j]
                    }
                    if !p.is_finite() {
                        return Err(self.life.fail(Error::Overflow(Stage::Window), None));
                    }
                }
            }
            if hop {
                let steps = ticks / 10;
                self.steps[((steps - 1) % 4) as usize] = core::mem::take(&mut self.step_sum);
                if steps >= 4 {
                    let p = mean(&self.steps, steps, 4, 10 * t);
                    if !p.is_finite() {
                        return Err(self.life.fail(Error::Overflow(Stage::Window), None));
                    }
                    integrated = Some(p);
                }
                range = self.cells[1].map(|(v, _)| v);
            }
        }
        Ok(Event { progress: self.life.commit(tick, hop), integrated, range })
    }
    // Continue private filter and tick state without advancing real diagnostics.
    fn tail(&mut self, plan: Plan<'_>, history: &mut [f64]) -> Result<()> {
        let t = u128::from(plan.rate() / 100);
        let n = u128::from(self.life.diag.analysis);
        let mut states = self.states;
        let mut sum = self.tick_sum;
        let mut ticks = self.ticks;
        for i in 1..=150 * t {
            let v = power(plan, &mut states, &[0.; 16]).map_err(|(s, _)| Error::Overflow(s))?;
            sum += v;
            if !sum.is_finite() {
                return Err(Error::Overflow(Stage::Window));
            }
            let end = n + i;
            if end % t == 0 {
                let count = (end / t) as u64;
                ticks[((count - 1) % 300) as usize] = core::mem::take(&mut sum);
                if count >= 300 && count.is_multiple_of(10) {
                    let p = mean(&ticks, count, 300, t as u64);
                    if !p.is_finite() {
                        return Err(Error::Overflow(Stage::Window));
                    }
                    history[(count / 10 - 30) as usize] = p;
                }
            }
        }
        Ok(())
    }
}

pub struct ProgrammeSlot {
    engine: Engine,
    report: Option<Report>,
}
const _: () = assert!(size_of::<ProgrammeSlot>() <= 80 * 1024);
impl ProgrammeSlot {
    pub const fn empty() -> Self {
        Self { engine: Engine::EMPTY, report: None }
    }
}

/// Offline programme meter. Supply history lengths from [Self::requirements].
/// Finish once, off the audio thread. Reset before reusing the slot.
pub struct Programme<'a> {
    plan: Plan<'a>,
    cap: u64,
    policy: Policy,
    slot: &'a mut ProgrammeSlot,
    i: &'a mut [f64],
    r: &'a mut [f64],
}
impl<'a> Programme<'a> {
    pub fn requirements(plan: Plan<'_>, max: u64, policy: Policy) -> Result<Requirements> {
        let (i, r) = plan.counts(max, policy);
        requirements::<ProgrammeSlot, f64>(i, r, false)
    }
    pub fn new(plan: Plan<'a>, cap: u64, policy: Policy, slot: &'a mut ProgrammeSlot, i: &'a mut [f64], r: &'a mut [f64]) -> Result<Self> {
        let req = Self::requirements(plan, cap, policy)?;
        if i.len() < req.integrated.count || r.len() < req.range.count {
            return Err(Error::Capacity);
        }
        *slot = ProgrammeSlot::empty();
        Ok(Self { plan, cap, policy, slot, i: &mut i[..req.integrated.count], r: &mut r[..req.range.count] })
    }
    pub fn push(&mut self, x: &[f32]) -> Result<Progress> {
        let ev = self.slot.engine.push(self.plan, self.cap, x)?;
        if ev.progress.hop_closed {
            let hop = ev.progress.analysis / u64::from(self.plan.rate() / 10);
            if let Some(v) = ev.integrated {
                self.i[(hop - 4) as usize] = v
            }
            if let Some(v) = ev.range {
                self.r[(hop - 30) as usize] = v
            }
        }
        Ok(ev.progress)
    }
    pub fn status(&self) -> Status {
        self.slot.engine.life.status
    }
    pub fn diagnostics(&self) -> Diagnostics {
        self.slot.engine.life.diag
    }
    pub fn report(&self) -> Result<Report> {
        self.slot.engine.life.report(&self.slot.report)
    }
    pub fn reset(&mut self) {
        *self.slot = ProgrammeSlot::empty()
    }
    pub fn finish(&mut self) -> Result<Report> {
        self.complete(Policy::CompleteWindows)
    }
    pub fn finish_with_1500ms_zero_input(&mut self) -> Result<Report> {
        self.complete(Policy::ZeroInput1500ms)
    }
    fn complete(&mut self, policy: Policy) -> Result<Report> {
        self.slot.engine.life.open()?;
        if self.status() == Status::Empty {
            return Err(Error::Empty);
        }
        if self.policy != policy {
            return Err(Error::Policy);
        }
        let diagnostics = self.diagnostics();
        let (i, r) = self.plan.counts(diagnostics.source, policy);
        if policy == Policy::ZeroInput1500ms
            && let Err(reason) = self.slot.engine.tail(self.plan, self.r)
        {
            let state = &mut self.slot.engine.life;
            state.status = Status::Invalid;
            state.diag.fault = Some(Fault { reason, source: None, lane: None, analysis: None });
            return Err(reason);
        }
        let report = Report {
            definition: self.plan.definition(policy),
            finalized: true,
            diagnostics,
            integrated: gate::integrated(&mut self.i[..i as usize]),
            range: gate::range(&mut self.r[..r as usize]),
            cells: self.slot.engine.cells.map(gate::cell),
        };
        self.slot.report = Some(report);
        self.slot.engine.life.status = Status::Finished;
        Ok(report)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn canonical_words() {
        for (s, t) in [(0, 0), (1 << 31, 1 << 63)] {
            for x in [0, 1, 0x7fffff, 0x800000, 0x800001] {
                assert_eq!(sample(f32::from_bits(x | s)).to_bits(), if x < 0x800000 { 0 } else { f64::from(f32::from_bits(x | s)).to_bits() });
            }
            for x in [0, 0x2cffffffffffffff, 0x2d30000000000000, 0x2d30000000000001] {
                assert_eq!(clamp(f64::from_bits(x | t)).to_bits(), if x < 0x2d30000000000000 { 0 } else { x | t });
            }
        }
    }
}
