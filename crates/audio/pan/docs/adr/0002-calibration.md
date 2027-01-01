# 0002 · Exact calibration and surround conversion

This supersedes the provisional exclusions in the [contract](0001-contract.md).
A consumer needs a specified center and explicit routing between both
surround configurations. Use separate functions for constant power and
exact center. Preserve the older gain package's decimal divisor. A path
migrates as a whole, with its own output comparison.

## Amplitude

For attenuation A in {3, 4.5, 6} dB, raise each unrounded constant-power
component to A/(10 log10 2). Use the nearest binary64 exponent and portable
power, then narrow once. Center is the nearest binary32 to 10^(−A/20).
The old divisor 3.0103 changes 204 of 1,194 words on the hundredths grid.
Require both reference tables in qualification and check monotonicity and
mirror exhaustively for each shipping law. Reopen on any reversal or
platform difference. Exact center does not imply constant summed power.

The independently confirmed 597 rows in `tests/exact.txt` have SHA-256
`dffb4db6e2cb34ae9b5b7bf7fb4b9ed0a845f2c6525a4d58c5510bf1f3edccc5`
with LF endings. Columns give the level in dB, integer hundredths,
nominal position, position word, left word and right word. FNV-1a over
little-endian output words is `ff01792cd00a38e5`. The ordinary repository
check verifies the SHA-256 of the file bytes. The package test also
reconstructs the full text including labels, positions and line endings.

## Surrounds and headroom

Map generic surrounds to the corresponding side at unity, with no rear
contribution. Fold both side and rear at unity into the same-side surround.
This preserves a speaker-locked source and the generic round trip. A split
of √3/2 and 1/2 would increase the return by 2.71 dB with that fold.
The side-only choice moves the apparent location toward the side.

Expose linear amplitude gains for every row. All coefficients are
nonnegative. The sum bounds equal-peak input and is attained by identical
in-phase unit inputs. For equal RMS and zero pairwise correlation the RMS
gain is the square root of the sum of squared coefficients. This second
quantity is not a peak bound. Compute in binary64 with portable square root.
Silent rows return zero for both. No scaling, even when the coherent gain
exceeds one. Reopen on evidence that a supported conversion needs new roles.

## Spatial work reserved for later

See the [layout extension policy](0003-layout-growth.md). Future work
includes spatial panning over a speaker layout including height and
binaural rendering with head-related transfer functions.

Speaker names identify roles. A later geometry table keyed by Speaker can
supply azimuth and elevation without adding fields to enum variants. A
direction panner could consume that table in Layout order. A separate
headphone renderer could consume the same ordered speakers plus per-ear
filters. Neither operation needs a new matrix representation.

Layout describes speaker feeds only. Stereo means a speaker pair. A future
binaural output should be a distinct ear-signal type outside Layout, with
explicit monitoring and export paths. It cannot be passed as a layout to
the matrix constructor. Channel count alone cannot identify either meaning.
No phase-one name or operation needs removal. Native spatial panning,
headphone monitoring and explicit binaural export are future work. Data
selection and licensing are separate decisions.
