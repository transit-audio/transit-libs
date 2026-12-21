# 0003 · Report preparation costs

Supersedes limits in [0001](0001-contract.md) and
[0002](0002-fractional.md). See [repository policy](../../../../../docs/adr/0018-resource-policy.md).
Keep the original domain, source and rounding rules. Remove fixed
count, scratch and work refusals. Empty input remains Count.
The earlier 98,304 qualification and 96,000-duration witness are
regression cases. Test 260,000 starts, plus failure and cancellation.
No allocation or arithmetic change on the render path.

Default constructors have no policy budget. Callers needing a bound use
the resource-aware variants, inspect estimates before allocation and read
usage even on failure. Count visited rows and wide limb scans separately.
A visit allowance includes both. Bytes measure requested live table and
scratch payloads, excluding caller data, stack and allocator overhead.
Reserve each at most once. A tight byte allowance can admit a map that
never needs the estimated scratch. No partial result on failure.
Cancellation is cooperative between rows, including replay.

A valid map spans at most 2^41 durations. Reduced q is below 2^53,
so width times 2q stays below 2^95. The 96-bit filter can straddle
at most one threshold. A base-2^32 signed comparison digit including
carry stays in i128. For small denominators below 2^56, split the
accumulated numerator into quotient and remainder before scaling.
A joint numerator can require 97 bits, so scan four small digits.
Wide scratch needs at most 53 bits per factor plus 128 guard bits.
Compute sizes in widened arithmetic before converting to address sizes.

For MIDI periods every reduced denominator divides 960,000,000.
The existing LCM path therefore stays small regardless of prefix length.
No special conversion path is necessary. General preparation is linear
unless an uncertain threshold follows loss of the small denominator.
Exact replay is quadratic in the worst case, linear in scratch. For two
maps use their combined size. Bulk preparation also searches both maps
per union knot. Reopen on new domains, precision or accounting changes.

[Explicit policy](0004-policy.md) supersedes optional allowances and implicit unlimited work.
