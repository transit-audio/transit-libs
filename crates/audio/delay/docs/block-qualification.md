# B1 revision 2 qualification supplement

## Origin

This supplement was independently authored from the authorized G1 material, the author's earlier qualification work and the supplied B1 revision 2 requirements.

No subject implementation, subject output, external reference, project files or other authors' material was consulted.

No tools, commands, delegation or file access were used. No execution or verification claim is made.

## Binding and inclusion

The independent chronology lives in tests/oracle/block_reference.rs.

The package registers tests/block_pins.rs as a standalone Rust 2024 integration test target with transit_audio_delay available as the subject crate.

The binding module uses an infallible append method accepting a borrowed binary32 input slice and a shared read_block method accepting newest age followed by a mutable binary32 destination slice.

The reviewed public declarations matched the provisional binding without any behavioral change.

The existing reviewed G1 constructor, capacity accessor, reset, advance, integer reader, fractional reader and error variants are used directly.

## Independent model

The reference stores binary32 representations in chronological order with the oldest sample first.

Appending a short block retains the appropriate suffix of the existing chronology and places incoming samples after it. A block at least as long as capacity supplies the entire retained chronology.

For newest age k, the chronological interval ends exclusively at N minus k plus one. Checked subtraction of the requested length determines its beginning.

This interval construction validates the age before inspecting the extent and avoids forming k plus B minus one for an invalid request.

The reference has its own tests against literal examples and repeated single-sample shifts.

A separate subject instance receives only G1 advances for appended samples. Block outputs and state observations are compared against both independent chronology and this single-sample instance.

The harness uses bounded arrays and safe Rust. Reference shifting, exhaustive checks and test scratch storage belong to qualification. They impose no implementation strategy on the subject.

## Coverage

The tests exercise startup silence, singleton windows, empty operations, oversized appends, every valid small-window extent, invalid ages, unavailable extents, changed initial positions, repeated reads, independent destinations, exceptional payloads, resets and mixed traces.

Rejected reads are checked against the exact InvalidAge variant. Destination representations, current logical state, subsequent advances, subsequent appends and subsequent reads are examined.

The existing G1 fractional checks distinguish exact zero-fraction representations from interior NaN classification.

Large boundary cells use frame counts 64, 512 and 4096. They exercise single and triple reads with effective delays D through D plus T minus one. Infeasible requests must reject explicitly.

## Separate benchmark design

The deferred benchmark will use an independent wrap-aware copying reference with exactly N history elements. Its append path will retain the newest input suffix for oversized input and split ordinary transfers at the physical end of storage. Each read will copy its requested chronological interval into a separate caller destination.

The subject and reference will receive identical deterministic source samples and initial logical histories.

Each benchmark cell will identify frame count, capacity, initial position, number of reads and the complete ordered delay tuple.

The frame counts will be 64, 512 and 4096. One-read cells will use a single delay. Three-read cells will use distinct delays D, D plus one and D plus two.

For each frame count, the planned delay bases include zero, one and the frame count. Capacity selection will include power-of-two and irregular values below, equal to and above the applicable required extent wherever those relationships are mathematically possible.

For a single read the required extent is B plus D. For three reads the joint required extent is B plus D plus two. All additions will be checked.

Aligned starting positions and positions immediately before wrap will be reported separately.

An infeasible cell will execute as a rejection control outside timing. A three-read cell will qualify for timing only when all three requested intervals are available.

Each timed operation will append once and perform exactly the stated number of independent reads. History length, input, initial position and destination lengths will match between paths.

The benchmark will check every output representation and every final logical age against an independent chronological expectation outside measured regions.

The planned experiment uses a discarded warmup and at least eight retained trials with alternating execution order. Each cell will report minimum, lower quartile, median and upper quartile for both paths and paired ratios.

Individual cells will remain visible. No aggregate result will replace a slower cell.

## Limitations

The block interface remains under qualification.

The tests cannot establish asymptotic costs, absence of allocation, absence of scratch storage or physical copy counts solely through public observations.

Different physical history layouts remain permitted.

Finite test windows and traces cannot exhaust all representable slice lengths or elapsed-input counts.

The separate benchmark is designed here and awaits the requested delivery of its source.
