# 0004 · Contiguous full-width reads

Extend [0002](0002-contiguous.md) to big-endian signed 8, 16 and 32,
little-endian signed 16 and big-endian binary64. The incremental path
assembles each word and repeats format selection. These five encodings
allow fixed-width conversion of complete words without padding checks.
Keep floating-point payloads as bits. Leave partial-width words on the
checked path. The inspector accepts little-endian signed 8, 24 and 32,
but we lack comparable measurements for those three combinations.

Use the existing bounded contiguous prefix, staged input and fallback.
Keep the caller's scratch contents, first refusal, usage and progress
for each call schedule. Preserve seeking and incremental operation.
No additional allocation, I/O, dispatch requirement or API migration.

## Authorship and qualification

The original isolated implementation session extended its own reader.
The separate test session supplied synthetic mono and stereo cases,
including distinct integer bytes and scratch checks. We replayed the
recorded commands and verified the output bytes against those sessions.
Neither author received a prototype or the other session's new code.

[Earlier experiments](https://github.com/transit-audio/transit-libs/issues/24)
found layout sensitivity in mono binary32 on macOS and 20-bit stereo
on x86-64. Those measurements concern an earlier implementation. Repeat
both isolated and combined comparisons with duplicate baselines for
this revision. Reopen for a repeatable neighboring slowdown or changes
in sample bits, refusals, scratch or progress.

## Partial-width control

[The first native trial](https://github.com/transit-audio/transit-libs/actions/runs/51857193885)
showed a repeatable increase on 12- and 20-bit reads with Rust 1.90,
including 11–15% on Linux ARM64. Keep full-width selection outside the
incremental loop. The validated width is the precision rounded up to
whole bytes, so zero to seven bits can be unused. Check only the low
byte of each word, in channel order. Verify both byte orders, invalid
padding and first-warning positions before accepting the change.
