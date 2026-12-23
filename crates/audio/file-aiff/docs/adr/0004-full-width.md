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

[Windows comparisons](https://github.com/transit-audio/transit-libs/issues/24)
found large improvements on the five paths. Separate buffer addresses
distorted the first 24-bit comparison. Compare identical-source controls
with reused buffers and isolated binaries. Check 20-bit stereo separately
on a quiet host. Require independent review and native measurements before
landing. Reopen for a reproducible neighboring slowdown or any difference
in output, progress, scratch contents or resource refusals.
