# transit-time-rate-map

Map output frames to musical positions using an explicit phase increment.
A code represents 2^-70 tick. Supply a verified sample threshold from the
same map revision for a sample anchor. Keep transport and clock control
in the caller. See the [contract](docs/adr/0001-contract.md).

~~~rust
use transit_time_rate_map::{map, Anchor, Context, Cost, Entry, Request, Segment, G};
let req = Request {
    context: Context::default(), first: 20, frames: 64, cycle: None, cuts: &[],
    entry: Entry::Fresh { anchor: Anchor::default(), rate: G / 32, bound: None },
};
let mut storage = [Segment::default(); 1];
let result = map(req, Cost { frames: 64, cuts: 0, segments: 1 }, &mut storage).unwrap();
assert_eq!(result.failure, None);
assert_eq!(result.cursor().next_due().phase, 2 * G);
assert_eq!(result.cursor().last_rendered().unwrap().phase, 63 * G / 32);
~~~

Enumerate the same map separately for each event index. Use the minimum
unserved frame across readers. Keep only earlier occurrences, commit
the corresponding cursor and append only the clipped prefix to history.
Pass that exclusive end as the final argument to `History::played`.
Reuse an index across runs with unchanged revisions, system and cycle.
