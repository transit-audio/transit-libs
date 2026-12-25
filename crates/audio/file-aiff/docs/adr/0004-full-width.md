# 0004 · Read additional full-width words in contiguous windows

Extends [0002](0002-contiguous.md). The original incremental loop repeats
word assembly and format selection for every sample. Use the same bounded
prefix and fallback for signed big-endian 8, 16 and 32-bit, little-endian
16-bit and big-endian binary64. Preserve floating-point words as bits.
Keep the existing 24-bit and binary32 loops together in a separate
specialization. Partial-width words still require padding checks.

A combined dispatch was sensitive to code placement. Two specializations
duplicate some instructions but share the accounting and progress logic.
Neither specialization needs new caller storage, allocation, API changes
or migration. Retain frame seeking, split-input staging and first-denial
behavior. No file access or scheduling moves into the decoder.

The inspector also accepts full-width little-endian (`sowt`) 8, 24 and
32-bit words. They retain incremental decoding. The five paths above
have paired measurements and targeted comparisons. The same evidence
is missing for those three combinations. Full width alone does not
justify another specialization.

## Qualification evidence

The [Windows investigation](https://github.com/transit-audio/transit-libs/issues/24)
identified a buffer address bias in the initial 24-bit comparison.
Use reused buffers, duplicate-source controls and separate executables.
The [first native run](https://github.com/transit-audio/transit-libs/actions/runs/51386235502)
and [Mac repeat](https://github.com/transit-audio/transit-libs/actions/runs/51386905819)
show why neighboring paths need both layouts. On macOS ARM64, mono
binary32 took 1.044 times baseline in isolation and 1.084 times baseline
when linked together. Duplicate baseline ratios were 0.987 and 1.030.
The loop is unchanged. A consumer may still see a slowdown.

In the [independent Linux comparison](https://github.com/transit-audio/transit-libs/issues/24#issuecomment-8077283406)
on x86-64 and ARM64 the five new paths took less than 8.1% of baseline
time for both mono and stereo. Mono binary32 ratios were 0.972 to 1.005.
The earlier 1.28 ratio for stereo 20-bit did not recur. Its x86-64 cost
rose 4.9–5.7% in the shared binary but differed by less than 1% in
separate builds. On ARM64 it varied by at most 1.3% in either layout.
These results describe those builds and do not predict every consumer.

Require independent review and native measurements before landing.
Reopen for a reproducible neighboring slowdown
or any difference in output, progress, scratch contents or resource
refusals.
