# 0002 · Arithmetic failures are not clock steps

This supersedes the step eligibility rule in [0001](0001-contract.md).
Transit 9cda423a, case `replay871_fit_arithmetic_guard`, has two
internally consistent lines separated by 2^40 + 1 ns. Their offset
exceeds the local domain. The four-point step probe ignores the offset,
so a successful probe can discard history and return warmup indefinitely.
The original replay at 6de81baf did not exercise this case.

Only model failures (spread, slope, rate or residual) can initiate step
recovery. On arithmetic or revision failure, return the specific rejection,
withdraw the snapshot, retain the normal bounded history and increment
the saturating rejection count. Do not infer a discontinuity. A retry
after a genuine model failure still reports its own result.

Reporting the error while silently pruning the window would leave a
false break in the counters and affect subsequent fits. Retrying cannot
restore an exhausted revision. Consumers must handle rejection separately
from warmup and fence withdrawn snapshots. Accept a longer recovery
interval instead of reconstructing the legacy restart. The application
can apply its warmup policy while preserving the rejection cause.
Check application placement separately from library recovery. Keep the
unadapted replay strict to expose differences.

No change to valid fit arithmetic, observation thinning, bounds or
snapshot conversions. Reopen if a recoverable numerical condition can
be distinguished from an unrepresentable coordinate without guessing
at the source of a clock break.
