# 0003 · Skip leading positive zeros in scalar blocks

Extend the [planar rule](0002-planar.md) to individual blocks, including
channels left after a four-channel group. With both memories clear and a
positive-zero input, finite coefficients produce signed-zero products.
Adding the cleared first memory yields positive zero. Cleanup clears both
new memories. By induction the leading run can stay untouched. Resume at
the first other bit pattern, including negative zero. With either memory
live, start at sample zero to preserve the tail.

The initial whole-block shortcut saved work on silence but repeated the
prefix on every late onset. A tiny final impulse that leaves both memories
clear reproduced the cost every block. On a 5900X at 57% CPU busy with
Rust 1.99.1 this cost 5–8% over the sample loop. The
[prefix investigation](https://github.com/transit-audio/transit-libs/issues/11#issuecomment-7967634653)
suggested using the scan result even for partial silence. This avoids
reprocessing those samples. A clear filter still checks the first active
sample and pays branch overhead. A gain-only section can stay clear
throughout active audio.

Keep the four-channel loop unchanged. No new state, allocation, caller
flag or API migration. Verify sample and state bits, all prefix lengths,
planar remainders, and full call costs on native targets. Reopen if active
costs regress consistently or the memory cleanup contract changes.
