# 0033 · Native FLAC output

Exporters need lossless compression of ordered integer planes with
independent verification and explicit completion. Extend the existing
[reader and verifier](0032-flac-verification.md) with a writer that
borrows memory and returns writes to the caller. Retain the same PCM
packing dependency and private audio checksum. No new dependencies,
threads, I/O runtime or change to the reader's admission rules.

An external runtime encoder would change deployment and portability.
A single buffered output would impose a file-size memory cost. Instead,
accept a bounded initial reservation and require a seekable destination.
The caller owns durability, failure recovery and delivery. Existing
readers need no migration. See the [output contract](../../crates/audio/file/flac/docs/adr/0003-writer.md).

Require independent decoding, exact checksums and input words, stable
bytes under different append partitions, bounded work and failure
controls. Reconsider for new coding methods, a different sink protocol
or a change to channel interpretation.

[0034](0034-writer-recovery.md) amends retry and completion after refusal.
