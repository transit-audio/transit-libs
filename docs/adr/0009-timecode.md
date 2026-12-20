# 0009 · Independent timecode conversion

Extends [0002](0002-dependencies.md) with a time domain and a tier-zero
package, `transit-time-timecode`. The [consumer review](../migrations/timecode.md)
identifies two clients, timeline navigation and machine control. They need
the same frame boundaries but disagree on invalid input. A conversion can
currently return a sample in the preceding frame.

Implement the [integer contract](../../crates/time/timecode/docs/adr/0001-boundaries.md)
independently. No imports of application code or fixtures. Keep the project
notice and license pair under [0007](0007-source-credit.md). Use no dependencies,
features, heap or floating point. Keep caller-specific formatting, MIDI,
clock policy and persistence out of the package. A shared application crate
would pull session concerns into standalone clients. Extending the audio
reader would make time conversion depend on a filter and its math backend.

Use exact boundary tests, an independent label enumeration and an isolated
version-only consumer. No automatic migration. Callers must explicitly choose
the new semantics and retain compatibility for stored offsets when necessary.
Reopen if a new cadence, consumer or rounding rule requires a different API.
