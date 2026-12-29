# 0004 · Two AIFF-C integer identifiers on input

Extends [0001](0001-contract.md). Some producers use the AIFF-C
identifiers `in24` and `in32` for uncompressed signed big-endian PCM.
The [Apple identifier table](https://developer.apple.com/documentation/quicktime-file-format/sound_sample_descriptions)
identifies their widths. The byte order in this profile is supported
separately by the producer files recorded in 0001.

Accept exactly those four-byte identifiers with COMM sample sizes 24
and 32 respectively. Keep the original identifier in the inspected layout.
Report a conflicting size as malformed precision. Preserve the unsupported
encoding error and original bytes for all other previously unsupported
identifiers, including case variants, `42n1` and `23ni`.

Reusing the existing signed big-endian representation keeps partial reads,
stride, seeking, resource accounting and frame boundaries independent of
the identifier. A separate decoder would duplicate the same arithmetic.
Inferring width from the identifier would conceal a contradictory field.

Callers that previously handled these two identifiers as unsupported now
receive a layout or a structural error. Writers and their output profiles
stay unchanged. Retain strict size, version, description and padding checks.
Qualify exact codes, wrong widths, split frames, declared bounds, seeks
and producer files before claiming support. Reopen for evidence of a
conflicting interpretation or a separate need for export.
## Evidence

The original implementation and fixture authors worked separately from
an input-only extension to the previous profile (SHA-256
`8fc3bf638fdc0a4a4990a77c49af4458c638b54c4125a6f32f5e48ffe736cb35`).
Workspace restrictions were instructed and audited, without an OS sandbox.
The reviewer checked the logged reads and writes against the approved
inputs and resulting files. The author instructions are retained separately
because recipient logs store encrypted message bodies. Neither author
received external files, product source or third-party code.

On Windows x64 the unchanged independent adapter read the original
SoundFile 0.14.0 / libsndfile 1.2.2 files from 0001. Both layouts retained
the identifier, 48 kHz, one channel and three frames. The signed codes
matched the producer inputs exactly.

| Identifier | First | Second | Third |
| --- | ---: | ---: | ---: |
| `in24` | −4,194,304 | 0 | 2,097,152 |
| `in32` | −1,073,741,824 | 0 | 536,870,912 |

The corresponding little-endian files retained their unsupported encoding
errors. This check covers one producer. Independent synthetic cases exercise
three-channel order, every split, partial staging, frame bounds, seeking,
exact identifiers and conflicting widths.
