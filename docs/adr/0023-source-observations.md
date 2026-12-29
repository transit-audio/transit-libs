# 0023 · Share source observations between AIFF and PCM

Supersedes only the dependency-free requirement in [0021](0021-aiff.md).
A container reader and consumers of encoded byte spans both need the same
source counts before narrowing. Duplicating fields and classification risks
different fault attribution. Normalizing through an f32 destination would
discard raw words. Reuse [PCM observations](../../crates/audio/pcm/docs/adr/0005-observed-decode.md)
directly while preserving AIFF codes and float payloads.

Allow one normal versioned dependency from transit-audio-file-aiff to
transit-audio-pcm. PCM remains safe no_std, MIT OR Apache-2.0, with no
features, build script, heap or dependencies. No other graph change.
Check the manifest, resolved edge and isolated version-only consumer.
PCM must be available before packaging AIFF for release. Existing calls
need no migration. Reopen for another edge, a change in precision or
a consumer that needs different reporting semantics.
