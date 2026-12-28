# 0001 · Reader scope and provenance

The [workspace decision](../../../../../docs/adr/0023-wav.md) separates
inspection from frame access. The package owns neither storage nor
scheduling. It does not repair files, choose a decoder or produce floats.

## Evidence before access

Keep declarations separate from the ranges the source has proved. A
confirmed length promises coverage. Disjoint windows alone cannot prove
the gap between them. Use half-open absolute byte ranges. Check arithmetic
before converting offsets into indices relative to the current window.
An odd absolute base is legal. Chunk padding follows payload length.

Identify the numeric field that supplied a bad size. An all-ones
marker can select a dedicated size or a table entry. A length violation
then points to that declaration and retains the affected child occurrence.
A marker violation points to the marker itself. Missing storage points
to the missing bytes. Preserve the inline and resolved evidence together.

Retain the earliest findings that fit. A single proof event can establish
several findings. Report those in ascending order of the original
offending field offset, then profile condition order for equal offsets.
Never reorder an earlier proof behind a later one. Count every omission. A full
diagnostic buffer must not change the walk. A resource limit can stop
the walk and leaves the remaining scope unchecked. Never classify a
resource refusal as damage to a file. Reject direct frame access when
findings remain, even if none fit in the destination.

RIFF uses inline sizes. RF64 and BW64 need the leading extended size
information. Preserve the distinction between an RF64 sample count and
the reserved BW64 bytes. [EBU Tech 3306 v1.1](https://tech.ebu.ch/docs/tech/tech3306v1_1.pdf)
pages 8 and 10 include
the count among the mandatory extended values. This profile compares
the literal count even when zero. A mismatch with a proved integral
frame count is a finding, including for PCM. This is a strict eligibility
decision for this reader. BW64 reserved bytes supply no count. Keep unknown
metadata opaque and report unsupported tags or full subtype identifiers
separately from malformed fields.

Support integer PCM and IEEE binary32 and binary64, including the exact
corresponding extensible identifiers. BW64 here is PCM only. A missing
float fact chunk is a distinct finding. Zero audio bytes are valid given
a consistent layout and counts. The pad value is an observation. Preserve
a channel mask even when its population differs from the channel count.
Unused channels remain unassigned, high surplus positions are ignored,
and reserved bits beyond the low 18 are a finding. Do not infer routing.

## Delivery

Select an aligned subrange inside both declared and proved audio.
Positions stay relative to the original audio start. Check source
revision before exposing bytes. A completed split frame precedes the
direct run. Never expose a partial frame, consume past capacity or
charge a staged byte twice. A seek either commits and clears staging or
preserves position and staging. Bound seek travel per explicit batch.
Only a whole-frame position permits starting a new batch.

Use typed caller storage and explicit work and occupancy ceilings.
Reserve each indivisible operation before advancing. Earlier accepted
work remains charged. A confirmed truncation, temporary need for input
and an empty end cursor are separate outcomes.

## Source record

The frozen requirements dated 2026-12-28 have SHA-256
`9bccb6a063977bac3434de38a27d1b0c28b765c55167af72258a85318a427b34`.
The field references used to prepare them are the
[RIFF and WAVE specification](https://www.mmsp.ece.mcgill.ca/Documents/AudioFormats/WAVE/Docs/riffmci.pdf),
[WAVEFORMATEX](https://learn.microsoft.com/en-us/windows/win32/api/mmreg/ns-mmreg-waveformatex),
[WAVEFORMATEXTENSIBLE](https://learn.microsoft.com/en-us/windows-hardware/drivers/ddi/ksmedia/ns-ksmedia-waveformatextensible),
[EBU Tech 3306](https://tech.ebu.ch/docs/tech/tech3306v1_1.pdf)
and [ITU-R BS.2088-2](https://www.itu.int/dms_pubrec/itu-r/rec/bs/R-REC-BS.2088-2-202511-I%21%21PDF-E.pdf).
This is a limited direct-access profile. It makes no certification or
interoperability claim for untested producers.

Review any proposed change to diagnostic order, access eligibility,
source identity, storage or accounting against independent split-input,
sparse extent, malformed field and retry tests. No existing caller must
migrate to this package.

## Independent authorship

The implementation and test authors received separate, logged inputs.
Both received the same requirements. Only the qualification author
received the numerical workload sizes. Both worked without tool calls.
The coordinator compared the recorded prompts with the packet digests,
checked session logs for outside reads and commands, and reconciled
the returned files against the recorded responses. The test author
then received public declarations for binding. No existing reader,
product code, producer files or generated audio served as author input.

Earlier starts with inherited project context, blocked reads or an older
requirements digest were excluded. No output from those starts was used.
Isolation used instructions and a subsequent audit. This record does
not claim operating-system isolation. Integration included module paths,
Rust formatting and automatic Clippy fixes. The original authors handled
behavioral revisions in their respective roles.

The [qualification record](../qualification.md) explains fixture origins,
the independent model and the limits of the observations. The first
bound run found a missing range for an empty metadata occurrence and
a model that expected two simultaneous uses of one staging stride.
The reader now retains the empty span. The model independently computes
the unconsumed suffix when storage still holds the completed frame.
The test resubmits that suffix and verifies the reconstructed bytes.

[Decision 0002](0002-evidence.md) describes how findings and returned
evidence may grow before adoption.
