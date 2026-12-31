# transit-realtime-publish

Share a latest value or settle one result per generation. Read the
[contract](docs/adr/0001-contract.md) before use. Operations are exposed
on x86-64 and AArch64 with 64-bit atomics. Native qualification pending.

~~~rust
use transit_realtime_publish::{Snapshot, Read, Terminal, Outcome};
let slot = Snapshot::<2>::new().unwrap();
let mut writer = Snapshot::writer(&slot).unwrap();
let sequence = writer.publish(&[10, 20]).unwrap();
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
