# 0003 · Skip clear scalar blocks

Extend the [planar rule](0002-planar.md) to individual blocks, including
channels left after a four-channel group. Mono and stereo otherwise run
the full recurrence even when silent. Require both memories to be clear
and every input bit pattern to be positive zero. With finite coefficients,
a signed-zero product plus cleared first memory rounds to positive zero.
Cleanup clears both new memories, so induction covers the entire block.
Testing only input loses tails. Comparing samples numerically can preserve
negative zero where the recurrence produces positive zero.

Keep the existing recurrence for all other inputs. This costs at most one
additional linear scan for a late nonzero input and no extra storage. Avoid
a caller silence flag or persistent state. No API or migration change.

[Paired Windows measurements](https://github.com/transit-audio/transit-libs/issues/11#issuecomment-7964552191)
on a Ryzen 5 5600X measured median time ratios of 0.166–0.222 for silent
mono and stereo and 0.999–1.011 for active input across two compilers.
A slowdown on a loaded 5900X did not reproduce on the 5600X. On the
5900X at 57% CPU busy (Rust 1.99.1), a tiny impulse at the end of every
otherwise clear block cost 5–8% over the sample loop. This forces a full
scan and recurrence every time while leaving state clear. Check native
ARM64 and compare sample and state bits before adoption. Reopen for a
repeatable active regression or a change to zero handling.
