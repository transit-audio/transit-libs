# transit-audio-peak

Measure the highest finite sample magnitude in a block without clipping.
Use separate calls per channel or take the largest block result for a
linked reading. This measures stored samples only. Inter-sample peaks can
be higher.

~~~rust
use transit_audio_peak::sample_peak;
let left = sample_peak(&[-1.25, 0.5]);
let right = sample_peak(&[0.75, f32::NAN]);
assert_eq!(left.max(right), 1.25);
~~~

See the [contract](docs/adr/0001-contract.md) and [notice](NOTICE).
Licensed under MIT OR Apache-2.0.

To count excluded values in the same pass, use the report.

~~~rust
let report = transit_audio_peak::sample_peak_report(&[-1.25, f32::INFINITY, f32::NAN]);
assert_eq!(report.peak, 1.25);
assert_eq!(report.nonfinite, 2);
~~~
