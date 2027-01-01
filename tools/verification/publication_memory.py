"""Bounded reads-from safety check. No scheduler, timings or production imports."""
from itertools import product


def writer(values, handoff, fault):
    # Modification order per location is writer order. The handoff edge is
    # Drop -> successful reacquisition (one writer, no concurrent stores).
    events = []
    for version, present in enumerate(values, 1):
        if version == 4 and fault != "wrap":
            # Three-bit counter already at the last usable even value.
            break
        if handoff == version:
            events.extend([("claim", 0), ("claim", 1)])
        events.append(("load", 2 * (version - 1)))
        events.extend([("seq", (2 * version - 1) % 8), ("present", present)])
        if present:
            events.extend([("a", version), ("b", version)])
        events.append(("seq", 2 * version % 8))
    return events


def explore(events, fault):
    # Overapproximation. Keep the coherence and synchronizes-with edges
    # required by all three arms. Do not assume a total order over locations.
    # Every read chooses a source store, including initialization. A release
    # read brings all the source writer's ancestors into the next read.
    stores = {name: [-1] for name in ("seq", "present", "a", "b")}
    ancestors = {-1: frozenset()}
    before = frozenset()
    for i, (loc, value) in enumerate(events):
        if loc == "claim":
            if value == 1 and fault == "no handoff":
                before = frozenset()
            continue
        if loc == "load":
            # A new owner must see exactly the last even marker. Test this
            # before assuming a deterministic writer sequence below.
            possible = [j for j in stores["seq"] if not any(
                k > j and k in before for k in stores["seq"])]
            if possible != [stores["seq"][-1]]:
                return (events, "writer may reuse sequence", possible)
            assert (events[possible[0]][1] if possible[0] >= 0 else 0) == value
            continue
        stores[loc].append(i)
        before = before | {i}
        ancestors[i] = before

    def loads(loc, history):
        for i in stores[loc]:
            if any(j > i and j in history for j in stores[loc]):
                continue  # write-read coherence
            data = events[i][1] if i >= 0 else 0
            # Conservative for negative controls: omit any release sequence
            # through a relaxed store. The real arms use no relaxed stores.
            seen = history if loc == fault else history | ancestors[i]
            yield i, data, seen

    accepted = rejected = 0
    for start, first, h0 in loads("seq", frozenset()):
        if first % 2:
            rejected += 1
            continue
        for _, present, h1 in loads("present", h0):
            for _, a, h2 in loads("a", h1) if present else [(-1, 0, h1)]:
                for _, b, h3 in loads("b", h2) if present else [(-1, 0, h2)]:
                    for end, last, _ in loads("seq", h3):
                        if end < start:  # read-read coherence
                            continue
                        if first != last and fault != "omit validation":
                            rejected += 1
                            continue
                        expected = next((e[1] for e in reversed(events[:start]) if e[0] == "present"), 0) if start >= 0 else 0
                        if (start != end and first == last) or present != expected or (present and (a != first // 2 or b != a)):
                            return (events, start, end, present, a, b)
                        accepted += 1
    return accepted, rejected


def campaign(fault=None):
    counts = [0, 0]
    prefixes = 0
    for values in product([0, 1], repeat=4):
        for handoff in (None, 2, 3):
            events = writer(values, handoff, fault)
            if fault != "wrap":
                assert events == writer(values[:3], handoff, fault)
            for stop in range(len(events) + 1):
                result = explore(events[:stop], fault)
                if len(result) != 2:
                    if fault is None:
                        raise AssertionError(result)
                    print(fault, "witness", result)
                    return
                prefixes += 1
                counts = [x + y for x, y in zip(counts, result)]
    if fault is not None:
        raise AssertionError("survivor " + fault)
    print("prefixes incl duplicate prefixes", prefixes, "accepted/refused candidates", counts)


if __name__ == "__main__":
    # One copy per distinct complete three-publication history. The
    # synchronized handoff and overlapping prefixes repeat these cases.
    unique = [explore(writer(values, None, None), None)
              for values in product([0, 1], repeat=3)]
    assert all(len(counts) == 2 for counts in unique)
    print("complete histories accepted/refused", *map(sum, zip(*unique)))
    campaign()
    for mutation in ("present", "a", "b", "omit validation", "no handoff", "wrap"):
        campaign(mutation)
