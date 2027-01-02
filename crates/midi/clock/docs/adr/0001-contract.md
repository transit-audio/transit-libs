# 0001 · MIDI Clock cadence

Accepted. Implement [0027](../../../../../docs/adr/0027-clock-cadence.md) in safe core Rust. Use integer moments on up to 25 points and exact quotient and remainder for both output conversions. Absolute floating timestamps lose low bits. Endpoint fits discard internal evidence. Retain a single line and separate historical admission from current availability.

Snapshots are typed values. Their 12 words are for same-version trusted transfer. Bit fields follow the order of 0027, least significant first. Opaque generation identifiers must never be reused. A break clears the fitted line. Rollback preserves the accepted window except during quarantine, where it restarts the clean count and clears that window. At a simultaneous count and serial eviction report the serial constraint when the width-limited list still exceeds 255.

Require all-pairs comparison and recorded hardware qualification before adoption. No default tuning or migration. Reopen on new time sources or unmet budgets.

[0029](../../../../../docs/adr/0029-clock-messages.md) adds the complete-message
codec and ordered source count. The cadence estimator remains independently usable.

[0002](0002-receipts.md) adds untimed loss positioning and period selection.
