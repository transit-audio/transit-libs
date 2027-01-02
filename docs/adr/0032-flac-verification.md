# 0032 · Seek and verify native FLAC

Extend [0031](0031-flac.md) with bounded random access and explicit
whole-stream verification. A sampler can request an excerpt without
a mandatory linear scan. A worker checking an import can pay for the
linear scan once and retain an index. A random landing alone cannot
establish integrity of the recording.

Use [PCM](../../crates/audio/pcm/docs/adr/0006-code-planes.md) to
pack signed codes for the audio checksum. This replaces the standalone
dependency rule for FLAC. Duplicating the sign-extension rules risks
divergence at non-byte widths. PCM adds no dependencies, feature
switches, runtime services or change of license. Keep the format's
legacy MD5 private to verification. It cannot establish authenticity.
No new dependency on a general digest package is needed.

Existing frame callers need no changes. Require independent checks of
sample positions, packed bytes, complete-stream results and failed
read atomicity. See the [package decision](../../crates/audio/file/flac/docs/adr/0002-access.md).
Reopen for a writer, new integrity policy or different allocation model.

[0033](0033-flac-output.md) extends the package to native output.
