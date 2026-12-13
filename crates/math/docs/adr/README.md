# Architecture decisions for transit-math

These records describe the original Transit implementation at
[95fdb46a](https://github.com/transit-audio/transit/blob/95fdb46a67ac44a7da0a510f4e645a7d28f361fd/crates/math/src/lib.rs). **Inherited** means the decision was accepted in
Transit and defines the baseline for the standalone import. It does not imply
that a package has shipped or that this repository has run the tests.

| Decision | Compatibility question |
| --- | --- |
| [0001 · Portable arithmetic](0001-portable-arithmetic.md) | Can a build feature or CPU change the last bit? |
| [0002 · Gain and pan](0002-gain-and-pan.md) | Where does rounding happen, and which results are exact? |
| [0003 · Fourier transforms](0003-fourier-transforms.md) | Which transform sizes, buffers and normalization can callers rely on? |

The [import checklist](../../../../docs/math-import.md) tracks verification.
The source links below each decision point to the original tests until the
library is available here. Host thread management, mixer routing, application
release schedules and device budgets stay in Transit.

For a change to a contract, write a new numbered record, link the decision it
supersedes and explain how callers migrate. Include alternatives, compatibility
risks, before-and-after measurements and tests that could disprove the proposal.
