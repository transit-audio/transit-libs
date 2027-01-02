"""Offline comparisons of Clock-aligned period readings. See docs/capture.md."""
from bisect import bisect_left
from collections import Counter
from fractions import Fraction as F
from statistics import median
import re


def readings(data, keys):
    """Require exactly the supplied generation/serial sequence, including reopens."""
    lines = data.split(b"\n")
    ended = lines[-1] == b""
    if ended:
        lines.pop()
    if not lines:
        raise ValueError("external line 1: missing header")
    keys = iter(keys)
    for n, raw in enumerate(lines, 1):
        newline = ended or n < len(lines)

        def require(ok, reason):
            if not ok:
                raise ValueError(f"external line {n}: {reason}")

        def positive(word, bits):
            require(re.fullmatch(rb"[1-9][0-9]*", word) and int(word) < 1 << bits,
                    f"expected positive u{bits}")
            return int(word)

        require(len(raw) + newline <= 256, "line too long")
        line = raw.removesuffix(b"\r") if newline else raw
        if n == 1:
            require(line == b"midi-reading 1", "expected midi-reading 1")
            continue
        key = next(keys, None)
        require(key is not None, "extra Clock")
        fields = line.split(b" ")
        require(len(fields) == 4, "expected four fields")
        generation, serial, token, stall = fields
        require((generation, serial) == key, "Clock identity mismatch")
        require(stall in (b"-", b"0", b"1"), "invalid stall flag")
        rate = None
        if token != b"-":
            p, sep, q = token.partition(b"/")
            rate = F(positive(p, 128), positive(q, 64) if sep else 1)
        yield rate, None if stall == b"-" else stall == b"1"
    if next(keys, None) is not None:
        raise ValueError(f"external line {len(lines)+1}: missing Clock")


def episodes(rows, observed):
    # Boundary before Clock i. Consecutive transport records delimit empty episodes.
    starts = [(0, None, "open")]
    gaps = {}
    for field in ("event", "receipt"):
        for line, _ in observed[field]["inferred_omissions"]:
            gaps.setdefault(line, []).append(field)
    i = 0
    for r in rows:
        if r.kind == "clock":
            if r.line in gaps:
                starts.append((i, r.line, "gap_" + "_".join(gaps[r.line])))
            i += 1
        elif r.kind not in ("poll", "reopen"):
            starts.append((i, r.line, r.kind))
    for (a, line, reason), (b, _, _) in zip(starts, starts[1:] + [(i, None, None)]):
        yield a, b, line, reason


def recovery(seq):
    tail = seq[-4:]
    target = median(tail) if len(tail) == 4 and all(tail) else None
    first = within = None
    for i, rate in enumerate(seq, 1):
        if rate is not None:
            if first is None:
                first = i
            if target and abs(rate - target) * 100 <= target:
                within = i
                break
    return dict(first=first, settled_ns=float(target) if target else None, within_one_pct=within)


def distribution(deltas):
    # Comparisons use fractions. Convert only the reported values.
    ordered = sorted(deltas)
    n = len(ordered)
    result = dict(n=n)
    for k in (1, 10, 50):
        result[f"over_{k*1000}_ppm"] = sum(abs(x)*1000 > k for x in ordered)
    if n:
        result.update(min_ppm=float(ordered[0]*10**6), max_ppm=float(ordered[-1]*10**6),
                      **{f"p{q}_ppm": float(ordered[(n*q-1)//100]*10**6) for q in (5, 50, 95, 99)})
    return result


def reference_periods(rows):
    prev = None
    for r in rows:
        if r.kind in ("start", "stop", "continue", "loss", "cut"):
            prev = None
        if r.kind != "clock":
            continue
        if prev is None or prev.ref is None or r.ref is None:
            yield None
        else:
            yield F(r.ref - prev.ref, int(r.fields[4]) - int(prev.fields[4]))
        prev = r


def grade(seq, truth):
    eligible = current = one = five = 0
    for period, ref in zip(seq, truth, strict=True):
        if ref is None:
            continue
        eligible += 1
        if period is not None:
            current += 1
            # Relative tempo error is |reference period / measured period - 1|.
            distance = 100 * abs(ref - period)
            one += distance > period
            five += distance > 5 * period
    return dict(eligible=eligible, current=current, over_one=one, over_five=five,
                availability=current/eligible if eligible else None,
                conditional=[one/current, five/current] if current else None,
                unconditional=[one/eligible, five/eligible] if eligible else None)

def labels(data, clocks):
    lines = data.split(b"\n")
    ended = lines[-1] == b""
    if ended:
        lines.pop()
    if not lines:
        raise ValueError("truth line 1: missing header")
    result = {}
    previous = 0
    for n, raw in enumerate(lines, 1):
        newline = ended or n < len(lines)

        def require(ok):
            if not ok:
                raise ValueError(f"truth line {n}: invalid label or order")

        def positive(word):
            require(re.fullmatch(rb"[1-9][0-9]*", word) and int(word) < 1 << 64)
            return int(word)

        require(len(raw)+newline <= 256)
        line = raw.removesuffix(b"\r") if newline else raw
        if n == 1:
            require(line == b"midi-truth 1")
            continue
        fields = line.split(b" ")
        require(len(fields) >= 2)
        key = positive(fields[0])
        require(key in clocks and key > previous)
        previous = key
        kind = fields[1]
        require({b"step": 4, b"stall": 2, b"ramp": 3, b"end": 2}.get(kind) == len(fields))
        args = []
        if kind == b"step":
            args = [positive(x) for x in fields[2:]]
            require(args[0] != args[1])
        if kind == b"ramp":
            slope = fields[2]
            args = [positive(slope.removeprefix(b"-")) * (-1 if slope.startswith(b"-") else 1)]
        result[key] = (kind.decode(), *args)
    return result


def labeled_ranges(rows, marks):
    start = None
    index = 0
    for r in rows:
        if r.line in marks or r.kind not in ("poll", "clock"):
            if start is not None:
                yield start, index, line, label
                start = None
            if r.line in marks and marks[r.line][0] != "end":
                start, line, label = index, r.line, marks[r.line]
        index += r.kind == "clock"
    if start is not None:
        yield start, index, line, label


MICRO = 2_500_000_000_000_000


def first_hit(seq):
    return next((i for i, v in enumerate(seq, 1) if v), None)


def label_scores(ranges, rates, stalls, truth):
    scores = []
    for a, b, line, (kind, *args) in ranges:
        row = dict(line=line, kind=kind, clocks=b-a, parameters=args)
        scores.append(row)
        if kind == "step":
            old, new = args
            sign = 1 if new > old else -1
            jump = abs(new-old)*100
            allowance = 1 if jump >= old*5 else 2 if jump == old else None
            row.update(double=new == 2*old, allowance=allowance)
            crossings = {k: [None if p is None else sign*(2*MICRO - (old+new)*p) >= 0
                             for p in v[a:b]] for k,v in rates.items()}
            base = first_hit(crossings["external"])
            deadline = base+allowance if base and allowance else None
            row["deadline"] = deadline
            for name, mid in crossings.items():
                crossed = first_hit(mid)
                # Old-side returns are reported separately from exact repeats.
                tail = rates[name][a+deadline:b] if deadline is not None else []
                row[name] = dict(half=crossed,
                                 late=None if deadline is None or b-a < deadline and not crossed
                                 else crossed is None or crossed > deadline,
                                 old_side_after=sum(x is False for x in mid[deadline:]) if tail else None,
                                 old_exact_after=sum(p*old == MICRO for p in tail if p) if tail else None)
        elif kind == "stall":
            for name, flags in stalls.items():
                span = flags[a:b]
                hit = first_hit(span)
                known = None not in span[:hit]
                row[name] = dict(first=hit, observed=known)
            base = row["external"]
            deadline = base["first"]+1 if base["observed"] and base["first"] else None
            row["deadline"] = deadline
            hit = row["library"]["first"]
            row["late"] = None if deadline is None or (not hit and deadline > b-a) else not hit or hit > deadline
        else:
            for name, seq in rates.items():
                errors = [(abs(MICRO/p-MICRO/t), t) for p, t in zip(seq[a:b], truth[a:b]) if p and t]
                row[name] = dict(n=len(errors), peak_ppm=None, lag_ms=None)
                if errors:
                    row[name].update(peak_ppm=float(max(e*t for e,t in errors)*10**6/MICRO),
                                     lag_ms=float(max(e for e,_ in errors)*1000/abs(args[0])))
            for k in ("peak_ppm", "lag_ms"):
                x, y = row["library"][k], row["external"][k]
                row["added_"+k] = x-y if x is not None and y is not None else None
    return scores


def compare(section, rows, outside, seq, series, marks):
    """Map library events to the next Clock without losing the original event lines."""
    table = series["periods"]
    lines = [r["line"] for r in table]
    flags = [False]*len(lines)
    losses = Counter()
    for line, *_ in series["stalls"]:
        pos = bisect_left(lines, line)
        if pos < len(flags):
            flags[pos] = True
    for line, _ in series["withdrawals"]:
        losses[bisect_left(lines, line)] += 1
    ext, status = outside
    rates = dict(external=ext, library=seq)
    stalls = dict(external=status, library=flags)
    cells = dict(both=0, library_only=0, external_only=0, neither=0)
    paired = []
    deltas = []
    for i, (p, q) in enumerate(zip(seq, ext, strict=True)):
        cell = ("both" if q else "library_only") if p else ("external_only" if q else "neither")
        cells[cell] += 1
        delta = None
        if p and q:
            delta = (p-q)/q
            deltas.append(delta)
        paired.append([table[i]["serial"], cell, float(delta*10**6) if delta is not None else None,
                       flags[i], status[i], losses[i], bool(i and ext[i-1] and not q)])
    recovery_rows = [dict(line=line, reason=kind, clocks=b-a,
                          **{k: recovery(v[a:b]) for k,v in rates.items()})
                     for a,b,line,kind in episodes(rows, section["observed"])]
    truth = list(reference_periods(rows))
    grades = {k: grade(v,truth) for k,v in rates.items()}
    grades["no_worse"] = None
    if grades["library"]["current"] and grades["external"]["current"]:
        x, y = grades["library"], grades["external"]
        grades["no_worse"] = [x[k]*y["current"] <= y[k]*x["current"] for k in ("over_one","over_five")]
    grades["new_severe"] = sum(1 for p,q,t in zip(seq,ext,truth) if t and p and 100*abs(t-p)>5*p
                                and (not q or 100*abs(t-q)<=5*q))
    first = {k: first_hit(v) for k,v in rates.items()}
    first["equal"] = None if not any(first.values()) else first["external"] == first["library"]
    grades["old_no_worse"] = (grades["library"]["over_one"] <= grades["external"]["over_one"]
                              and grades["new_severe"] == 0)
    return dict(availability=cells, relative=distribution(deltas), episodes=recovery_rows,
                reference=grades if any(truth) else None, first=first,
                labels=label_scores(labeled_ranges(rows,marks), rates, stalls, truth),
                columns=["serial","availability","ppm","library_stall","external_stall",
                         "library_withdrawals","external_withdrawal"], rows=paired)

def self_test(score, exe):
    head = b"midi-clock 1 7 12 1250000\n"
    prefix = b"midi-capture 1 test 1 1\n"+head
    header = b"midi-reading 1\n"
    truth = b"midi-truth 1\n"
    trace = prefix + b"".join(f"{i+1} {i*20000000} 1 {i*20000000} {i*20000000} clock {i+1} {i+1}\n".encode()
                               for i in range(12))
    periods = ["-", "20000000", "-", "18000000", "42000000/2", "20000000"] + ["20000000"]*6
    ext = header + b"".join(f"7 {i+1} {p} {int(i==2)}\n".encode() for i,p in enumerate(periods))
    result = score(trace,exe,ext,truth+b"5 stall\n7 ramp -1000000\n")
    e = result["epochs"][0]
    assert e["external"]["withdrawals"] == [(5,"unavailable")]
    assert e["external"]["first"]["clock"] == 2
    assert e["external"]["periods"][3]["reference"]["period_error_ns"] == -2000000
    for v in e["paired"].values():
        assert v["availability"] == dict(both=10,neither=1,library_only=1,external_only=0)
        assert v["rows"][2] == [3,"library_only",None,False,True,0,True]
        assert v["relative"]["over_1000_ppm"] == v["relative"]["over_10000_ppm"] == 2
        assert v["relative"]["over_50000_ppm"] == 1
        assert v["reference"]["external"]["conditional"] == [0.2,0.1]
        assert v["reference"]["no_worse"] == [True,True]
        assert v["labels"][0]["late"] and v["labels"][1]["added_lag_ms"] < 0
        assert v["episodes"][0]["external"]["within_one_pct"] == 2
    # Replay the actual midpoint deadline on a planted tempo doubling.
    times = [i*20000000 if i < 16 else 300000000+(i-15)*10000000 for i in range(40)]
    jump = prefix + b"".join(f"{i+1} {t} 0 {t} {t} clock {i+1} {i+1}\n".encode() for i,t in enumerate(times))
    ideal = header + b"".join(f"7 {i+1} {20000000 if i<16 else 10000000} -\n".encode() for i in range(40))
    v = score(jump,exe,ideal,truth+b"19 step 125000000 250000000")["epochs"][0]["paired"]["line_event"]
    assert v["availability"]["external_only"] == 1 and not v["first"]["equal"]
    step = v["labels"][0]
    assert step["double"] and step["deadline"] == 2 and step["library"]["late"]
    assert step["library"]["old_side_after"] > 0 and v["reference"]["new_severe"] > 0
    boundary = distribution([F(1,1000),F(-1,100),F(1,20)])
    assert [boundary[f"over_{p}_ppm"] for p in (1000,10000,50000)] == [2,1,0]
    # A timely crossing cannot hide a later return to the old value.
    fall = [(0,6,1,("step",100000000,99000000))]
    old, new = F(MICRO,100000000), F(MICRO,99000000)
    readings_by_side = dict(library=[old,old,new,old,None,new],external=[new]*6)
    event, = label_scores(fall, readings_by_side, {}, [])
    assert event["deadline"] == 3 and event["library"]["late"] is False
    assert event["library"]["old_exact_after"] == event["library"]["old_side_after"] == 1
    assert recovery([old,None,new,new])["within_one_pct"] is None
    assert recovery([old,old,new,new,new,new])["within_one_pct"] == 1
    assert grade([F(100)]*4, [F(i) for i in (99,101,95,105)])["conditional"] == [0.5,0]
    assert grade([None], [F(10)])["conditional"] is None
    assert label_scores([(0,2,1,("stall",))], {}, dict(library=[False,False], external=[None,True]), [])[0]["late"] is None
    gap = head+b"0 0 clock 1 1\n20000000 20000000 clock 2 2\n60000000 60000000 clock 3 4\n80000000 80000000 clock 4 5"
    gap_ext = header+b"7 1 - -\n7 2 20000000 0\n7 4 - 0\n7 5 20000000 0"
    episode = score(gap,exe,gap_ext)["epochs"][0]["paired"]["line_event"]["episodes"][-1]
    assert (episode["line"],episode["reason"],episode["external"]["first"]) == (4,"gap_event_receipt",2)
    # Two generations can use the same serial. A stall on a poll aligns to
    # the next Clock, and a transport boundary with no Clocks stays empty.
    multi = head+b"0 - start 1 0\n0 0 clock 2 1\n20000000 20000000 clock 3 2\n500000001 - poll\n" \
                 b"520000000 520000000 clock 4 3\n530000000 - reopen 9\n0 - clock 1 1"
    other = header+b"7 1 - -\n7 2 20000000 0\n7 3 - 1\n9 1 - -"
    epochs = score(multi,exe,other.replace(b"\n",b"\r\n"))["epochs"]
    v = epochs[0]["paired"]["line_event"]
    assert v["rows"][2][3:6] == [True,True,1] and v["episodes"][0]["clocks"] == 0
    assert epochs[1]["paired"]["line_event"]["reference"] is None
    assert epochs[1]["paired"]["line_event"]["rows"] == [[1,"neither",None,False,None,0,False]]
    for bad in (b"",other[:-2],other+b"\n\n",other+b"\n9 2 - 1",other.replace(b"9 1",b"7 1"),
                other.replace(b"7 2",b"7 3"),other.replace(b"1\n",b"2\n",1),other+b"\r",
                *(other.replace(b"20000000",w) for w in [b"0",b"1/0",b"01",b"1/1/1",b"+1",b" 1",
                  b"1" * 257,str(2**128).encode(),b"1/"+str(2**64).encode()])):
        try:
            list(readings(bad,[(b"7",b"1"),(b"7",b"2"),(b"7",b"3"),(b"9",b"1")]))
        except ValueError:
            continue
        raise AssertionError("invalid external file accepted")
    for bad in [b"1 stall",b"3 step 2 2",b"3 ramp 0",b"3 step 1",b"3 end\n3 end",b"4 stall\n3 end"]:
        try:
            labels(truth+bad,{3,4})
        except ValueError:
            continue
        raise AssertionError("invalid truth file accepted")
    for bad in (header,ext+b"7 13 - 0\n"):
        try:
            score(trace,exe,bad)
        except ValueError as e:
            assert "external line" in str(e)
        else:
            raise AssertionError("external length mismatch accepted")
