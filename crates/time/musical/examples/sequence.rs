//! Off-thread caller trial. This owner retains both maps until the edit is built.
use transit_time_musical::{Change, Estimate, Failure, Frame, Limit::AtMost, Limits, PreparedMap, Report, Retime, Stop, Tempo, Tick};

struct Meter {
    available: usize,
    remaining: u128,
    live: usize,
    peak: usize,
}

impl Meter {
    fn run<T>(&mut self, call: impl FnOnce(Limits) -> Report<T>) -> Result<T, Failure> {
        let limits = Limits { bytes: AtMost(self.available - self.live), visits: AtMost(self.remaining) };
        let Report { result, usage } = call(limits);
        // A refused call still consumes completed work. Scratch dies on return.
        self.remaining -= usage.rows + usage.limbs;
        self.peak = self.peak.max(self.live + usage.peak_bytes);
        self.live += usage.retained_bytes;
        result
    }
}

pub fn main() {
    let events = |us| [Change { tick: Tick(0), tempo: Tempo::Micros(us) }];
    let first = events(500_000);
    let second = events(250_000);
    let mut meter = Meter { available: 1024, remaining: 6, live: 0, peak: 0 };
    let map = meter.run(|limits| Estimate::map(&first, limits, Stop::Never)).unwrap();
    let edit = Estimate::retime(1, 1).unwrap();
    let old = meter.run(|limits| PreparedMap::prepare(48_000, &first, limits, Stop::Never)).unwrap();
    let new = meter.run(|limits| PreparedMap::prepare(48_000, &second, limits, Stop::Never)).unwrap();
    assert_eq!(meter.live, 2 * map.rows);
    // The caller changes a ceiling for a retry without refunding earlier visits.
    let exact = meter.live + edit.rows;
    meter.available = exact - 1;
    assert_eq!(meter.run(|limits| Retime::prepare(&old, &new, limits, Stop::Never)).unwrap_err(), Failure::ByteLimit);
    assert_eq!(meter.live, 2 * map.rows);
    meter.available = exact;
    let batch = meter.run(|limits| Retime::prepare(&old, &new, limits, Stop::Never)).unwrap();
    assert_eq!((meter.live, meter.peak), (exact, exact));
    drop((old, new));
    meter.live -= 2 * map.rows;
    assert_eq!(meter.live, edit.rows);
    assert_eq!(batch.place(Frame(-5)), Ok(Frame(-3)));
    // Invalid input is rejected after two row visits. The retry has none left.
    let invalid = [first[0], first[0]];
    assert_eq!(
        meter.run(|limits| PreparedMap::prepare(48_000, &invalid, limits, Stop::Never)).unwrap_err(),
        Failure::Map(transit_time_musical::Error::Order)
    );
    assert_eq!(meter.remaining, 0);
    assert_eq!(meter.run(|limits| PreparedMap::prepare(48_000, &first, limits, Stop::Never)).unwrap_err(), Failure::WorkLimit);
    assert_eq!(meter.live, edit.rows);
    drop(batch);
    meter.live -= edit.rows;
    assert_eq!(meter.live, 0);
}
