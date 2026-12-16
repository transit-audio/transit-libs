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

## Source and license

From [Transit math](https://github.com/transit-audio/transit/tree/95fdb46a67ac44a7da0a510f4e645a7d28f361fd/crates/math).
Transit Libraries independently implemented the test input generator to
reproduce the original sequences. The transform comes from Transit math.

MIT OR Apache-2.0. See the packaged `NOTICE` file.
