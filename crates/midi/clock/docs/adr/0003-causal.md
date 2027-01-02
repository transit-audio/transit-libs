# 0003 · Causal timestamp and query checks

Amend [0027](../../../../../docs/adr/0027-clock-cadence.md),
[0029](../../../../../docs/adr/0029-clock-messages.md) and
[0002](0002-receipts.md). One future stamp can bias tempo and cause
later valid arrivals to be treated as rollbacks for an arbitrary time.
A query before the latest arrival previously exposed a fit from its future.

After normal input validation, compare a Clock stamp with its own
receipt. Equality is valid. On a lead consume the ordinal, serial and
receipt normally, including transport, gaps and due stalls. Clear phase,
fit and pending detection. Preserve the previous valid timestamp floor,
quarantine safeguards and historical admission with its original time.
Require two fresh admissible observations before a new line, subject to
the normal guards. A lead alone neither declares loss nor starts quarantine.
Rejecting the entire message would discard a real count and leave stale
support current. Substituting receipt would invent timing.

Snapshot status bit 49 flags the latest Clock's future stamp, including
before any accepted arrival. In that case a consumed serial without an
arrival is valid. Count the flag once after each accepted Clock. It
persists across controls until the next Clock or generation. Upgrade
both ends of the trusted transfer together. The receipt-free estimator
keeps its existing input rules.

An early query (the second field of `age`) yields neither current nor
held period, support, BPM nor advance. It does not manufacture expiry.
The comparison and break are bounded and allocate nothing. Hosts map
stamps causally into the receipt timeline and allocate fresh generations.
The library cannot infer a wrong clock origin from plausible timestamps.

Check positive leads from 1 ns to one hour, early queries, recovery,
late subscribers and exact replay on causal inputs. Reopen if a consumer
needs scheduled future times or a separate uncertainty model.
