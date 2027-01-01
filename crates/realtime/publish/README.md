# transit-realtime-publish

Share a latest value or settle one result per generation. Read the
[contract](docs/adr/0001-contract.md) before use. Operations are exposed
on x86-64 and AArch64 with 64-bit atomics. Native qualification pending.

~~~rust
use transit_realtime_publish::{Snapshot, Read, Terminal, Outcome};
let slot = Snapshot::<2>::new().unwrap();
let mut writer = Snapshot::writer(&slot).unwrap();
let sequence = writer.publish(&[10, 20]).unwrap();
use transit_realtime_publish::Observation;
assert_eq!(slot.observe(), Observation::Value([10, 20], sequence));
assert_eq!(slot.read(1).unwrap(), Read::Value([10, 20], sequence));
writer.publish_empty().unwrap();
assert!(matches!(slot.read(2).unwrap(), Read::Empty(_)));

let end = Terminal::<2>::new().unwrap();
let mut owner = Terminal::owner(&end).unwrap();
let mut producer = Terminal::producer(&end).unwrap();
owner.open(1).unwrap();
assert!(producer.claim(1, &[42, 7]));
assert!(!owner.close(1));
assert_eq!(end.read(1), Outcome::Won([42, 7]));
~~~

Enable the `arc` feature to pass a cloned Arc instead of a reference when
claiming a role. Create and finally release storage off the callback.
A contended read carries no data. Check freshness before using cached
words. A snapshot can coalesce updates. Keep a separate queue when
every edge matters. No claim validates another clock or storage slot.

Use `observe()` for one attempt when the caller chooses how to retry.
`Busy` means the last sequence load was odd, even if the first was even.
`Changed` means validation saw a different even sequence. Neither says
what the writer is doing now. Both map to a failed attempt in `read`.

Enable `test-hooks` only in separate test builds to force collisions.
Use `observe_with` and `publish_with` on disposable fixtures. Keep
callbacks off realtime threads and discard the slot after a panic.
With the feature enabled, even ordinary `publish` and `publish_empty`
check for a slot left odd by a panicking writer hook. Further writes
return `Err(Exhausted)`. Run tests without the feature as well to
exercise the shipping code.

~~~rust
#[cfg(feature = "test-hooks")]
{
    use transit_realtime_publish::{Observation, ReadPoint, Snapshot};
    let slot = Snapshot::<1>::new().unwrap();
    let mut writer = Snapshot::writer(&slot).unwrap();
    let result = slot.observe_with(|point| {
        if point == ReadPoint::BeforeValidation {
            writer.publish(&[7]).unwrap();
        }
    });
    assert_eq!(result, Observation::Changed);
}
~~~

Check the shipping graph with the release package, target and feature
selection using `cargo tree --locked -e normal,build --no-dedupe --prefix none -f "{p}|{f}"`.
Reject any transit-realtime-publish row listing `test-hooks`. Check each
shipping command separately. Never ship an all-features or test build.

Keep `test-hooks` out of dev-dependencies. Forward it through a
non-default feature of the consumer and enable it only in a separate
test invocation. Cargo can unify features during workspace tests or
all-targets builds even when the normal and build dependency check
passes. Such a release build can overwrite a shipping executable.
Package only the output of a dedicated shipping build in a separate
target directory.
