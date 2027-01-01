# Pan qualification

Run from the repository root with Python 3 and the selected native Rust toolchain.

```sh
python tools/verification/pan/generate.py --check
cargo test --locked -p transit-audio-pan
python tools/verification/pan/run.py full
```

The generator uses a Machin expansion, decimal sine series and direct
nearest-even significand rounding. Each row starts with a position word,
then left and right for constant power, three decimal-divisor laws and
three mathematical-center laws, in increasing attenuation order. The first
199 positions are nearest binary32 hundredths from −0.99 through +0.99.
Both 597-pair references have fixed byte fingerprints. The remaining
512 inputs mix seeded magnitudes and near-endpoint cases. Check exact
words on the grid and at most one binary32 step on the supplement. These
finite comparisons do not prove a global rounding bound. The public
exact-center function is checked against the parameterized probe and
the independent grid. The legacy divisor remains a comparison only.

Full mode walks both signs of all 1,065,353,217 magnitudes from zero to
unity for balance, constant power and all three exact-center laws. Check mirror bits, monotonicity,
interior normality and endpoints. Independently check binary64 subtraction
rounded to binary32 for balance. Hash the positive pair as left in the low
32 bits and right in the high 32, XOR then multiply modulo 2^64. Pin both
hashes across hosts. Repeat with FMA enabled where the host advertises the
x86 feature. AArch64 uses its native ISA. This tests output invariance,
without requiring or claiming an actual fused instruction.

The package tests check every layout pair. The table fingerprint includes
speaker ordinals, both dimensions and padded coefficient words for all
729 pairs. Check the sum for unit inputs and the uncorrelated RMS gain
against the independent column oracle, including silent outputs.

Default mode runs references and costs only. Eleven batches of 262,144
operations cycle through 4,096 positions, reporting minimum, median and
median absolute deviation in ns per call including loop and input overhead.
Measure gain with a runtime law parameter. Measure matrix construction,
headroom and copy separately using a 9.1.6 to stereo fold. Treat shared-host costs
as indicative. No comparison decides a production migration.
