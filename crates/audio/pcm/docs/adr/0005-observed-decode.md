# 0005 · Decode complete frames with source observations

Extend [0001](0001-contract.md). Encoded audio spans need classification
before precision is lost. A scan of the destination misses finite doubles
that overflow or round back to unity. A scan in a container parser repeats
conversion and cannot serve byte-only readers. Keep this primitive here
without a container dependency. Existing fixed-width calls remain unchanged.

The caller specifies channels, storage, absolute first frame, byte order
and integer precision. Accept offset or signed eight-bit and signed
16/24/32-bit containers with 1 through container-width valid bits at the
high end. Offset binary subtracts 128 before normalization. Require zero
unused low bits. Divide by the full container sign weight exactly in f64.
Observe before rounding once to f32. Preserve IEEE binary32 words exactly.
Narrow IEEE binary64 once with nearest-even and gradual underflow. No
NaN payload guarantee on narrowing. No clipping, substitution or dither.
This is lossy for doubles and integer precision above 24 bits. Keep raw
input for archival use.

Check shape, capacities and half-open u64 frame extent before modifying
anything. Clear one report per channel even on empty success. For padded
frames check every channel before committing any sample. On refusal name
the first bad absolute frame and zero-based channel in file order and
the complete prefix length. Leave the rest of the destination untouched.
Only the committed prefix contributes. An encoded cursor may already have
advanced. Stop at this refusal, including across staged and direct spans.

Record source nonfinites separately from finite magnitudes strictly above
one. Track their first absolute positions independently. No finite sample
means no maximum. Zero examined means unexamined. Absence of a first
position applies only to the examined span. Untouched and empty reports
never establish cleanliness. Narrowing overflow is absent until a double
is narrowed. It counts a subset of finite over-unity values, never add
the two. For example f64::MAX contributes one to both and zero nonfinites.

Bound work by channel count plus input bytes (at most one padding check
and one conversion per sample). No allocation, callback or shared state.
Test ties, signed extrema, strict refusal, split progress, input words and
rounding boundaries. Compare cost against specialized paths before adoption.
Reopen for measured layout costs or a concrete need for double output.

For a known storage width, load an exact byte array rather than copying
each sample to a variable-length temporary. The first dynamic-width
version took over a microsecond for 64 stereo binary32 frames on Windows
x64. Compare widths, padding refusals and both byte orders before adoption.
