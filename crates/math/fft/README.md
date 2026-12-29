# transit-math-fft

Deterministic real and complex radix-2 transforms with caller-owned buffers.

Use powers of two from 256 through 524,288. Forward transforms are unscaled. Inverse transforms scale by the reciprocal of the length. A table of N/2 complex entries covers supported lengths up to N. Real transforms use N/2 + 1 bins and real inverse needs N/2 complex scratch entries. Invalid lengths return FftError before writing output.

~~~rust
use transit_math_fft::{Complex, forward, inverse, twiddles};

let mut table = [Complex::<f32>::default(); 128];
twiddles(&mut table).unwrap();
let mut data = [Complex::<f32>::default(); 256];
data[0].re = 1.0;
forward(&table, &mut data).unwrap();
assert_eq!(data[42].re, 1.0);
inverse(&table, &mut data).unwrap();
assert_eq!(data[0].re, 1.0);
~~~

Requires Rust 1.90 or later. No standard library or heap is required in production. Use IEEE round-to-nearest with ties to even and gradual underflow.

Run `cargo test -p transit-math-fft` and `cargo bench -p transit-math-fft --bench fft` from the checkout. See [decisions](docs/adr/README.md) for compatibility details.

## Input headroom

For either precision let M be its largest finite value. A sufficient
limit on the magnitude of each real and imaginary input component is
M / 2^40, assuming a valid table with both components bounded by one.
This conservative estimate applies to one transform. Check the input
again for a subsequent transform. The library neither enforces this
limit nor rescales larger inputs to protect intermediate sums.

To see the margin, start with a component bound B = M / 2^40. One
butterfly forms two products per rotated component, adds or subtracts
them, then combines with one unrotated component. The exact magnitude
budget is 3B. Allow 4B for all intermediates and rounding. Repeat with
the enlarged bound through at most 19 stages. Paired stages count twice.
Inverse scaling comes after accumulation.

Real forward packs without arithmetic, uses at most 18 stages, then
splits. The half-sums and half-differences are bounded by the current
component budget before rotation. DC and Nyquist need just a sum or
difference. Real inverse first forms differences up to twice the input
budget and rotates before halving. Its largest intermediate budget is
4B before rounding. Allow a factor of eight for either real conversion
and four per complex stage. In each step the longest expression has
at most five rounded operations. With nearest-even, multiplying each
absolute contribution by (1 + 2^-24)^5 and allowing one least subnormal
per rounding fits inside the allowances for either precision. Thus the
complex budget reaches at most M / 4 and the real budget at most M / 2.
These are overflow bounds only. Cancellation can still lose precision.

## Source and license

From [Transit math](https://github.com/transit-audio/transit/tree/95fdb46a67ac44a7da0a510f4e645a7d28f361fd/crates/math).
Transit Libraries independently implemented the test input generator to
reproduce the original sequences. The transform comes from Transit math.

MIT OR Apache-2.0. See the packaged `NOTICE` file.
