use super::*;

// H16 design words, outermost first. The unfiltered phase preserves
// every input sample, independent of rounding in the interpolated phase.
const A: [u64; 16] = [
    0xbf62424e6a7d0d1c,
    0x3f64c32d8972c55d,
    0xbf700c965f308b49,
    0x3f77939ea6eefa41,
    0xbf80ac070c5e9ca8,
    0x3f86ec860f1c3db0,
    0xbf8ed902dab7c84b,
    0x3f947004a7eb26e9,
    0xbf9acf9f8f507793,
    0x3fa1850dad82ff4b,
    0xbfa6fb60f1219e8c,
    0x3fae97c21c39273a,
    0xbfb5092f1e6cbf25,
    0x3fbef54ea75e63ec,
    0xbfcaaa2c332fda6c,
    0x3fe454812a48a45c,
];
const B: [u64; 4] = [0xbf79a29111f4f800, 0x3fa3688e22c9b7ed, 0xbfc200971dd43bb0, 0x3fe37bf296cbb325];
const C: [u64; 3] = [0x3f8cb5007aed3ad2, 0xbfbaa3d1975af2fd, 0x3fe2e1c5b017efa2];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum PeakMethod {
    H16,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PeakDefinition {
    revision: u8,
    rate: u32,
    width: u8,
    method: PeakMethod,
}
impl PeakDefinition {
    pub fn rate(self) -> u32 {
        self.rate
    }
    pub fn width(self) -> u8 {
        self.width
    }
    pub fn method(self) -> PeakMethod {
        self.method
    }
}
pub struct PeakPlanSlot(PeakDefinition);
impl PeakPlanSlot {
    pub const fn empty() -> Self {
        Self(PeakDefinition { revision: 1, rate: 0, width: 0, method: PeakMethod::H16 })
    }
}
#[derive(Clone, Copy)]
pub struct PeakPlan<'a>(&'a PeakPlanSlot);
impl<'a> PeakPlan<'a> {
    pub fn requirements(rate: u32, width: usize, _method: PeakMethod) -> Result<Requirements> {
        admit(rate)?;
        if !(1..=16).contains(&width) {
            return Err(Error::Width);
        }
        requirements::<PeakPlanSlot, f64>(0, 0, false)
    }
    pub fn prepare(rate: u32, width: usize, method: PeakMethod, slot: &'a mut PeakPlanSlot) -> Result<Self> {
        Self::requirements(rate, width, method)?;
        slot.0 = PeakDefinition { rate, width: width as u8, method, revision: 1 };
        Ok(Self(slot))
    }
    pub fn definition(self) -> PeakDefinition {
        self.0.0
    }
    pub fn rate(self) -> u32 {
        self.definition().rate()
    }
    pub fn width(self) -> u8 {
        self.definition().width()
    }
    pub fn method(self) -> PeakMethod {
        self.definition().method()
    }
    pub fn delay_frames(self) -> f64 {
        17.875
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PeakValue {
    pub magnitude: Magnitude,
    /// Estimated inter-sample peak in dBFS, relative to unit magnitude.
    /// Short signals close to Nyquist can under-read without a finite bound.
    pub estimate_dbfs: InterSamplePeakEstimateDbfs,
    pub lane: usize,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PeakReport {
    definition: PeakDefinition,
    diagnostics: Diagnostics,
    finalized: bool,
    lanes: [Reading<PeakValue>; 16],
    overall: Reading<PeakValue>,
}
impl PeakReport {
    pub fn definition(&self) -> PeakDefinition {
        self.definition
    }
    pub fn diagnostics(&self) -> Diagnostics {
        self.diagnostics
    }
    pub fn is_final(&self) -> bool {
        self.finalized
    }
    pub fn lanes(&self) -> &[Reading<PeakValue>] {
        &self.lanes[..self.definition.width as usize]
    }
    pub fn overall(&self) -> Reading<PeakValue> {
        self.overall
    }
}

#[derive(Clone, Copy)]
struct Channel {
    a: [f64; 32],
    b: [f64; 8],
    c: [f64; 6],
    best: f64,
}

fn pair(history: &mut [f64], taps: &[u64], x: f64) -> Result<[f64; 2]> {
    let last = history.len() - 1;
    history.copy_within(1.., 0);
    history[last] = x;
    let mut acc = 0.;
    for (j, &word) in taps.iter().enumerate() {
        acc += f64::from_bits(word) * (history[j] + history[last - j]);
    }
    if !acc.is_finite() {
        return Err(Error::Overflow(Stage::Peak));
    }
    Ok([acc, history[taps.len()]])
}

impl Channel {
    const EMPTY: Self = Self { a: [0.; 32], b: [0.; 8], c: [0.; 6], best: 0. };
    fn first(&mut self, x: f64, count: usize) -> Result<()> {
        for &v in &pair(&mut self.a, &A, x)?[..count] {
            self.second(v, 2)?
        }
        Ok(())
    }
    fn second(&mut self, x: f64, count: usize) -> Result<()> {
        for &v in &pair(&mut self.b, &B, x)?[..count] {
            self.third(v, 2)?
        }
        Ok(())
    }
    fn third(&mut self, x: f64, count: usize) -> Result<()> {
        for &v in &pair(&mut self.c, &C, x)?[..count] {
            self.best = self.best.max(v.abs())
        }
        Ok(())
    }
    fn drain(&mut self) -> Result<()> {
        // Each finite convolution includes one final interpolated sample.
        // Never feed a spurious second phase into the following stage.
        for n in 1..=31 {
            self.first(0., if n == 31 { 1 } else { 2 })?
        }
        for n in 1..=7 {
            self.second(0., if n == 7 { 1 } else { 2 })?
        }
        for n in 1..=5 {
            self.third(0., if n == 5 { 1 } else { 2 })?
        }
        Ok(())
    }
}

pub struct PeakSlot {
    life: Life,
    channels: [Channel; 16],
    report: Option<PeakReport>,
}
const _: () = assert!(size_of::<PeakSlot>() <= 12 * 1024);
impl PeakSlot {
    pub const fn empty() -> Self {
        Self { life: Life::EMPTY, channels: [Channel::EMPTY; 16], report: None }
    }
}

/// 8x inter-sample peak estimate. Abrupt cuts and near-Nyquist signals can exceed it.
/// Includes every lane, even when its loudness weight is zero. Finish off thread
/// to include the delayed response to the end of the input.
pub struct Peak<'a> {
    plan: PeakPlan<'a>,
    slot: &'a mut PeakSlot,
}
impl<'a> Peak<'a> {
    pub fn requirements(_plan: PeakPlan<'_>) -> Result<Requirements> {
        requirements::<PeakSlot, f64>(0, 0, true)
    }
    pub fn new(plan: PeakPlan<'a>, slot: &'a mut PeakSlot) -> Result<Self> {
        Self::requirements(plan)?;
        *slot = PeakSlot::empty();
        Ok(Self { plan, slot })
    }
    pub fn status(&self) -> Status {
        self.slot.life.status
    }
    pub fn diagnostics(&self) -> Diagnostics {
        self.slot.life.diag
    }
    pub fn reset(&mut self) {
        *self.slot = PeakSlot::empty()
    }
    pub fn report(&self) -> Result<PeakReport> {
        self.slot.life.report(&self.slot.report)
    }
    pub fn push(&mut self, x: &[f32]) -> Result<Progress> {
        self.slot.life.check(self.plan.width(), u64::MAX, x)?;
        for (lane, (&v, c)) in x.iter().zip(&mut self.slot.channels).enumerate() {
            c.first(sample(v), 2).map_err(|e| self.slot.life.fail(e, Some(lane)))?;
        }
        Ok(self.slot.life.commit(false, false))
    }
    fn snapshot(&self, finalized: bool) -> PeakReport {
        let mut out = PeakReport {
            diagnostics: self.diagnostics(),
            definition: self.plan.definition(),
            finalized,
            lanes: [Reading::Incomplete; 16],
            overall: Reading::Incomplete,
        };
        if self.status() != Status::Empty {
            let mut best = 0.;
            out.overall = Reading::NoSignal;
            for (lane, c) in self.slot.channels[..self.plan.width() as usize].iter().enumerate() {
                out.lanes[lane] = if c.best < f64::from_bits(923 << 52) {
                    Reading::NoSignal
                } else {
                    Reading::Value(PeakValue {
                        lane,
                        magnitude: Magnitude(c.best),
                        estimate_dbfs: InterSamplePeakEstimateDbfs(20. * gate::log(c.best)),
                    })
                };
                if c.best > best {
                    best = c.best;
                    out.overall = out.lanes[lane]
                }
            }
        }
        out
    }
    pub fn latest(&self) -> Result<PeakReport> {
        self.slot.life.open()?;
        Ok(self.snapshot(false))
    }
    pub fn finish(&mut self) -> Result<PeakReport> {
        self.slot.life.open()?;
        if self.status() == Status::Empty {
            return Err(Error::Empty);
        }
        for (lane, c) in self.slot.channels[..self.plan.width() as usize].iter_mut().enumerate() {
            if let Err(reason) = c.drain() {
                self.slot.life.status = Status::Invalid;
                self.slot.life.diag.fault = Some(Fault { reason, source: None, lane: Some(lane), analysis: None });
                return Err(reason);
            }
        }
        let report = self.snapshot(true);
        self.slot.report = Some(report);
        self.slot.life.status = Status::Finished;
        Ok(report)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frozen_half_rows() {
        // Independent design words in stage order, outer tap first.
        let expected = [
            0xbf62424e6a7d0d1c,
            0x3f64c32d8972c55d,
            0xbf700c965f308b49,
            0x3f77939ea6eefa41,
            0xbf80ac070c5e9ca8,
            0x3f86ec860f1c3db0,
            0xbf8ed902dab7c84b,
            0x3f947004a7eb26e9,
            0xbf9acf9f8f507793,
            0x3fa1850dad82ff4b,
            0xbfa6fb60f1219e8c,
            0x3fae97c21c39273a,
            0xbfb5092f1e6cbf25,
            0x3fbef54ea75e63ec,
            0xbfcaaa2c332fda6c,
            0x3fe454812a48a45c,
            0xbf79a29111f4f800,
            0x3fa3688e22c9b7ed,
            0xbfc200971dd43bb0,
            0x3fe37bf296cbb325,
            0x3f8cb5007aed3ad2,
            0xbfbaa3d1975af2fd,
            0x3fe2e1c5b017efa2,
        ];
        assert_eq!(A, expected[..16]);
        assert_eq!(B, expected[16..20]);
        assert_eq!(C, expected[20..]);
    }

    #[test]
    fn impulse_drain_reaches_each_last_pair() {
        let mut channel = Channel::EMPTY;
        channel.first(1., 2).unwrap();
        channel.drain().unwrap();
        // After 31, 7 and 5 zeros the final nonzero input of each
        // stage is exactly at its oldest slot. Its value is the impulse
        // times the preceding stages' outer taps. A missed shift can
        // leave the peak unchanged while truncating this tail.
        for (history, word) in [(&channel.a[..], 0x3ff0000000000000), (&channel.b[..], 0xbf62424e6a7d0d1c), (&channel.c[..], 0x3eed411f6dbe3d2e)] {
            assert_eq!(history[0].to_bits(), word);
            assert!(history[1..].iter().all(|&v| v == 0.));
        }
    }
}
