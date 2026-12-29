# Programme measurement evidence

Will Ren (GitHub willren5) reported the fixtures in
[Transit #996](https://github.com/transit-audio/transit/issues/996) and
[Transit #998](https://github.com/transit-audio/transit/issues/998).
The [replay](../tests/willren5.rs) synthesizes binary32 input locally.
Run the complete release gate from the workspace root with

```sh
cargo test --release --locked -p transit-audio-loudness --test willren5 -- --include-ignored
```

The short suite checks the fourth and fifth lanes at widths six and eight
with explicit roles, including a silent result for excluded-only content.
A 500 ms 1 kHz sine at -20 dB RMS gives -19.9934453677 LUFS at unit
weight and -18.5012542412 at 1.41. At both direct rates it also checks
20 seconds at +33 dB RMS and both orders of 10 seconds each at -33 and
-20.2 dB RMS. The latter retain 100 of 197 windows.

The [reference table](../tests/willren5.csv) has 649 rows per rate.
Row zero is the over-range case. Enumerate the other rows in nested order

- 1000, 100, 440 and 1500 Hz
- loud level -20.20 through -19.80 dB RMS in 0.05 dB steps
- difference 12.700 through 12.900 dB in 0.025 dB steps
- quiet first, then loud first

Compute each 100 ms period in binary64 as sqrt(2) times 10^(dB/20)
times sin(2 pi f n/F), starting at zero. Round once to binary32. CRC32
covers the two periods in playback order, little endian. Repeat each 100
times. Preserve filter state across the join.

Expected values came from a separately authored Python/SciPy reference.
Filter the complete stream with the two K sections at the analysis rate,
sum squared output over complete 400 ms windows every 100 ms and gate
the powers. All 197 pass the absolute gate on this grid. Keep powers
above one tenth of their mean and compute -0.691 + 10 log10 of the
retained mean. Check counts and absence exactly, levels within 0.00001 LU,
and spread strictly below 0.1 LU per programme across these six rates only.

The four high rates use a test-only 48 kHz front end. Evaluate a
unit-sum Gaussian-windowed sinc at each output position, cutoff 22 kHz,
sigma 325 microseconds, radius ceil(F/500) source frames, zero outside
the programme. Only 44100 and 48000 Hz are public inputs. Passing this
grid does not qualify a high-rate API or establish a general error bound.

## Peak comparison

The [peak checks](../tests/peak.rs) use complete linear convolution
independently of the streaming stages. The binary64 words in
[peak.rs](../src/measurement/peak.rs) define H16. To reproduce the
design use SciPy 1.18.1 remez with length 4r-1, bands [0,f,0.5-f,0.5],
gains [1,0], sample rate 1, grid density 64 and 100 iterations. Use
(r,f) of (16,0.225), (4,0.115), (3,0.06) in order. Double coefficients,
zero odd indices and set index 2r-1 to one. At each stage insert one
zero between samples, convolve in full and keep both tails. Compare
maximum absolute magnitude and 20 log10 of that magnitude. The four
controls test an impulse, a sign change, an abrupt ending and a longer
deterministic sequence. They do not bound the error on arbitrary audio.

### Interpreting the estimate

`PeakValue::estimate_dbfs` reports 20 log10 of the estimated magnitude,
with unit magnitude at 0 dBFS. Use it as an estimate. It cannot guarantee
that reconstructed audio stays below a clipping threshold.

- **Steady sinusoids.** Through 0.45 times the sample rate, the analytical
  under-read bound is 0.15 dB relative to the continuous crest. The nearest
  point on the 8x grid can miss the crest by up to half a grid interval.
  At the band edge this costs about 0.136 dB, with up to 0.012 dB more
  from passband droop. The largest observed under-read was 0.113 dB
  at 4/9 of the sample rate.
- **Near Nyquist.** No finite under-read bound holds for short signals.
  At the worst phase, 100 samples of a unit sinusoid at 0.499 times the
  sample rate read about -7.4 dBFS. The observed segment can sit entirely
  near a null of the sampled envelope.
- **Abrupt signals.** Differences depend on the reference interpolator.
  Against a longer full-band filter the estimate was 0.08 dB lower for
  impulse pairs and 1.1 dB lower for 16 alternating full-scale samples.
  These examples give no general allowance for transients.
- **Maximum output.** For input samples in [-1, 1], the maximum output
  is bounded by +8.17 dBFS. The largest sum of absolute coefficients
  across the eight composite phases is approximately 2.561135.
  A constructed sign sequence
  reached +8.168648 dBFS. This bound concerns output relative to the
  input sample limit, independent of any continuous reconstruction.
