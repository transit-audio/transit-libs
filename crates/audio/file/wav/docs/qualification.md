# Independent bound qualification record

## Authorship and inputs

Role Q authored the reference equations, synthetic fixtures, acceptance tests and public-interface binding independently.

The approved inputs were author.md, qualification.md, the frozen profile.md dated 2026-12-28, and the subsequently supplied public declarations and coordination messages.

No production implementation, repository history, third-party example, referenced publication, external fixture or external source was consulted.

All material was transmitted through the logged message interface. The coordinator controls file creation, byte verification, execution and audit records.

## Bound suite

Support modules live under `tests/oracle/`. The integration-test root runs all cases without a configuration flag.

| File | Purpose |
| --- | --- |
| q_model.rs | Expected arithmetic, evidence geometry, accounting and frame delivery |
| q_fixtures.rs | Original dense and sparse synthetic source images |
| q_adapter.rs | Test-owned representations of observable public evidence |
| q_binding.rs | Binding to transit_audio_file_wav and scoped caller storage |
| tests/pins.rs (authored as q_tests.rs) | Integration-test root, inspection and independent oracle tests |
| q_access.rs | Selection, delivery, staging, resource and cursor tests |
| q_attribution.rs | Declaration, identifier and physical occurrence for moved findings |
| q_sources.rs | Selected length declarations, known-end trailer order and late format proofs |
| q_order.rs | Ordered findings, simultaneous proofs, storage capacities and budget stops |
| docs/qualification.md (authored as provenance.md) | Derivation and qualification record |

The integration-test root enables all tests directly. The binding creates real inspectors, obtains actual public reports, selects from the inspected report and uses real subject cursors.

Inspector records, table entries and finding storage are bounded by test fixture capacities. Cursor scratch is scoped independently for each cursor. No leaked allocation is required.

After correcting the empty metadata span and single-stride model,
the coordinator ran all 39 cases at `6338e15` with Rust 1.99.1 on
Windows x64 MSVC. All passed in debug and release. The packaged
archive and its separate consumer passed the same 39 cases. The
independent test author did not run the implementation.

The ordering suite distinguishes the field that proves a conflict from
the offending field. For example, when an inline data length contradicts
the extended size, the inline field completes the proof. The extended
size is the contradicted declaration. Its location precedes the marker
in that proof group. Already established findings stay in place.

On Windows x64 MSVC with Rust 1.99.1, the coordinator linked the
unchanged 21 ordering tests against the archived source of `6338e15`
using `rustc --test`. Twelve failed and nine passed. The corrected
reader passed all 60 cases with `cargo test -p transit-audio-file-wav
--locked --test pins`. This includes a dedicated form size below four
bytes. Its final byte proves both a child overrun and a short form.
The earlier child size field determines the first retained finding.

The coordinator ran 14 additional source-location cases with the
same Windows compiler against `15fd879`. Five failed and nine passed.
For example, an incomplete frame pointed to the escape at byte 93
instead of the selected length at byte 45. The corrected reader passed
all 74 cases in debug. The added cases also exercise a table-provided
length, trailers with known storage end and data before format.

Eight further cases check the finding's own identifier and physical
occurrence alongside reason and location. They include short format,
partial extension, short fact and short extensible payloads whose
lengths come from a table. All eight failed against `15fd879` using
that revision's public binding and passed against `c9f1292` with the
updated binding. The 82-case debug run used the same Windows compiler.
The test-only change leaves the reader untouched.

## Fixture derivation

The fixture writer emits explicit identifiers and little-endian unsigned fields. Physical child placement is calculated from authored payload lengths.

A form at base B with resolved size N ends at B + 8 + N. A child payload starts eight bytes after its header. Odd payload lengths contribute one subsequent pad byte.

The decorated image starts at 101 and ends at 193. Its form size is 84. Its five audio bytes occupy [167,172). Metadata follows the audio pad. The final metadata occurrence is present and has an empty payload at [193,193).

The extended fixtures use dedicated form and data values at relative offsets 20 and 28. The count or reserved space begins at 36. Table count begins at 44 and the first table entry begins at 48.

Identical count-space bytes distinguish RF64 count evidence from BW64 reserved storage.

The sparse images contain an 80-byte materialized prefix and at most eleven materialized tail bytes. Audio lengths cross the unsigned 32-bit boundary and extend through 2^40 bytes. Known-length inspection prohibits requests for the audio interval.

Malformed fixtures mutate individual declarations, identifiers, sizes, counts, extension fields and subtype bytes while preserving independently known physical storage.

The sample sequence uses deterministic unsigned multiplication, rotation, shifts and exclusive-or operations on the original relative byte index. Explicit floating-point and unused-bit patterns supplement that sequence.

## Expected observations

Ordinary PCM stored width is the ceiling of significant bits divided by eight. One stored byte is unsigned. Wider PCM is signed.

The stride is channels multiplied by stored width. Byte rate is the mathematical stride multiplied by rate. The oracle checks representability of the results separately from declared field agreement.

Declared and proved audio lengths have independent whole-frame quotients and remainders.

Coverage extends through connected evidence beginning at the supplied base. Discontinuous evidence leaves intervening gaps unproved.

The table oracle considers unused exact-identifier entries. No candidate leaves the size unresolved. Multiple candidates leave assignment ambiguous.

Findings capacity is varied from zero through two beyond the full observed count. Expected retained observations are exact ordered prefixes. Omitted counts, completion, public evidence and accounting are compared independently of retained capacity.

Resource tests use exact and one-short ceilings, independent storage capacities, simultaneous limits and explicit reservation precedence. Implementation-dependent inspection requirements are measured from the successful baseline. Independently calculable access costs are checked directly.

## Single-stride frame delivery

Let S be the positive frame stride, P the previous pending byte count, W the offered input length, R the requested frame count and K the caller delivery capacity.

The candidate input length is the smaller of W and the nonnegative difference between S times min(R,K) and P.

Let A equal P plus the candidate input length.

The complete frame count D is floor(A/S). The remainder T is A modulo S.

When P is positive and D is positive, the first delivered frame occupies the sole staging stride. The caller receives that completed frame by borrow. Subsequent complete frames occupy the original input window directly.

The staging stride must remain intact during that borrow. Consequently the incomplete suffix of T bytes remains unconsumed.

| Condition | Newly consumed bytes | New pending bytes |
| --- | ---: | ---: |
| Previous prefix completed and returned | Candidate minus T | 0 |
| Previous prefix remains incomplete | Candidate | T |
| No previous prefix | Candidate | T |

The cut point for a returned staged frame is equivalently D times S minus P newly consumed bytes.

The next required absolute input position equals the previous required position plus newly consumed bytes. It also equals the original audio origin plus the next original frame number multiplied by stride, plus the new pending count.

The oracle checks agreement between these two calculations.

For example, with stride six, two previously pending bytes and thirteen newly offered bytes, there are fifteen available bytes. Two frames complete. The first uses four new bytes to finish the staged frame. The second uses six directly borrowed bytes. Three trailing bytes remain unconsumed. The next submission begins ten bytes after the preceding submission start.

The arbitrary-schedule test obtains each new source window from the oracle's required absolute offset. Deferred suffix bytes therefore reappear at the start of the next submission. The test compares delivered content with the original source intervals, checks cumulative reconstructed contents and verifies the final examined byte count.

The individual delivery checks compare consumed bytes, delivered frames, pending bytes, next original coordinates, required offset, staged contents, direct contents, direct pointer identity and per-call accounting.

Deferred bytes receive no examined-byte charge until consumed. Completing a previous prefix does not charge its earlier bytes again.

## Workloads

The refill target is 65,536 frames. The fixture ceiling is 1,048,576 channel samples per submitted call.

| Channels | Whole frames per maximum fixture call | Target calls |
| ---: | ---: | ---: |
| 1 | 1,048,576 | 1 |
| 2 | 524,288 | 1 |
| 16 | 65,536 | 1 |
| 17 | 61,680 | 2 |
| 64 | 16,384 | 4 |

The seventeen-channel remainder is 3,856 frames. The sixty-four-channel workload uses four equal deliveries.

The eight-cursor workload uses independent scratch regions, 512-frame deliveries, overlaps of zero, four, sixteen and 320 frames, wrapping and deterministic alternative seek positions.

A second eight-cursor workload retains simultaneous fragments of different lengths and completes them in reverse cursor order.

The suite exercises unaligned host windows, original-coordinate subranges, failed seeks with staging, stale revisions, repeated empty-end requests, excess source and destination capacity, batch resets, travel limits and preserved encoded bit patterns.

## Binding assumptions

The supplied public declarations define the available observations.

Inspector reports are treated as current snapshots. Retained descriptor, table and finding slices are checked against public report counts.

The harness answers actual byte needs with source slices constrained by the authored schedules. Explicit presence confirmations and source-end declarations use the public inspector methods.

Public field values are converted to little-endian test observations. Expected source fields are never substituted for missing subject observations.

Direct delivery identity is checked against the submitted caller window. Staged contents are checked while the returned borrow remains valid.

The public API represents scratch shortages through explicit delivery state or access failures. The harness distinguishes these from temporary input needs and tests physical scratch capacity independently of the configured scratch ceiling.

## Remaining limitations

The public interface does not expose individual internal byte visits, table comparisons, descriptor comparisons or work-event histories. The suite checks public usage counters, observable requests and independently calculable accounting relationships.

The inspector has no separate public physical scratch argument. Its scratch ceiling is testable through Limits.

The staged delivery slice carries no independent absolute source-position field. Its original position is checked through expected contents, ordering, consumption and cursor progress.

Host-index conversion failures remain architecture-dependent.

The tests do not independently establish absence of internal allocation, hidden caches, unsafe implementation code or undocumented lifetime extension. Those properties require implementation and interface review.

No performance measurement, storage-latency claim, producer compatibility claim, recovery behavior or standards certification is asserted.

This revision was authored without compilation, execution, filesystem access, commands, delegation or external access.
