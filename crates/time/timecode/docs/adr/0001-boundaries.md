# 0001 · Signed frame boundaries and elapsed labels

Timeline navigation and machine control need deterministic, reversible frame
labels. A nearest-sample rule can select a sample in the previous frame.
For example, frame 2 at 30000/1001 fps and 48,000 Hz starts at sample 3,204.
Sample 3,203 belongs to frame 1. At 24 fps, frame −1 starts at −2,000.

## Contract

- Use safe, allocation-free `no_std` Rust 1.90 with no dependencies. Exact
  integer results are required on every target. Operations take bounded work
  independent of elapsed time. Use wide intermediates, including before
  taking a magnitude. No rounding via floats, wrapping or saturation.
- `Rate` has exactly 15 values. Integer cadences are `Fps24`, `Fps25`,
  `Fps30`, `Fps48`, `Fps50`, `Fps60`, `Fps100`, `Fps120`. Fractional
  cadences are `Fps23_976`, `Fps29_97`, `Fps47_952`, `Fps59_94` and
  `Fps119_88`. Their exact rates are the nominal bases 24, 30, 48, 60
  and 120 multiplied by 1000/1001. `Fps29_97Drop` and `Fps59_94Drop`
  change only the numbering. `Rate::ratio(self) -> (u32, u32)` returns
  exact frames per second as a reduced numerator N and denominator D.
- For signed sample S and frame F, `Rate::frame_at(self, sample: i64,
  hz: u32)` returns floor(S × N / (Hz × D)). `Rate::first_sample(self,
  frame: i64, hz: u32)` returns ceil(F × Hz × D / N). Both return
  `Result<i64, Error>`. Accept 8,000 through 768,000 Hz inclusive.
  Reject invalid rates with `Error::InvalidSampleRate` before arithmetic.
- `Rate::label(self, frame: i64) -> Label` represents every signed frame.
  Public fields are `negative: bool`, `hours: u64`, and `minutes`, `seconds`,
  `frames` of type `u8`. Elapsed hours never wrap at midnight. Sign applies
  to the whole count. Accept either sign on zero and emit positive zero.
- `Rate::frame_number(self, label: Label) -> Result<i64, Error>` rejects
  minutes or seconds above 59 and frame fields at or above the nominal base
  with `Error::InvalidField`. Next reject skipped labels with
  `Error::SkippedLabel`. At second zero of each minute except multiples of
  ten, drop rates omit frame fields 0–1 or 0–3 respectively. Frame numbers
  stay contiguous. One elapsed label hour has 107,892 or 215,784 frames.
- Report `Error::Overflow` for results outside i64, including a first sample
  before i64::MIN. All public types support Copy, Clone, Debug, Eq and PartialEq.

## Consequences

Reject ambiguous input. Keep parsing, wrapping at 24 hours, subframes,
offsets and any legacy rounding adapter with callers. Never reinterpret saved
offsets automatically. Test invalid fields, signed limits, all rates, adjacent
samples and label transitions independently. Reopen if consumers require
different policies or a rate outside this set.

See [0002](0002-division.md) for the bounded division schedule.
