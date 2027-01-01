# 0001 · Fixed words and source record

The package implements the snapshot and reusable terminal protocols
of workspace decision 0028. The Rust implementation and synthetic tests
were written independently from behavioral requirements. No application
code, trace data or external dependency is included.

Use one writer per snapshot and one owner and producer per terminal.
Every access to shared data is sequentially consistent. Reject attempts
outside 1 through 16. Refuse widths outside 1 through 19 at construction.
Qualify target lowering and callback cost before realtime adoption.
Reopen for additional writers, weaker ordering or other targets.

[0002](0002-observation.md) extends snapshot observation and testing.
