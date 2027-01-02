"""Offline comparisons of Clock-aligned period readings. See docs/capture.md."""
from bisect import bisect_left
from collections import Counter
from fractions import Fraction as F
from statistics import median
import re
from hashlib import sha256


def readings(data, keys, digest):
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
            require(line == b"midi-reading 1 "+digest.encode(), "expected midi-reading 1 and trace SHA-256")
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
    target = None
    for end in range(len(seq), 3, -1):
        tail = seq[end-4:end]
        if all(tail):
            target = median(tail)
            break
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

def labels(data, clocks, digest):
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

        if len(raw)+newline > 256:
            raise ValueError(f"truth line {n}: line too long")
        line = raw.removesuffix(b"\r") if newline else raw
        if n == 1:
            require(line == b"midi-truth 1 "+digest.encode())
            continue
        fields = line.split(b" ")
        require(len(fields) >= 2)
        key = positive(fields[0])
        require(key in clocks and key > previous)
        previous = key
        kind = fields[1]
        require({b"step": 5, b"stall": 3, b"ramp": 3, b"end": 2}.get(kind) == len(fields))
        args = []
        if kind in (b"step", b"stall"):
            args = [positive(x) for x in fields[2:]]
            if kind == b"step":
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


def exposure(seq):
    n = sum(x is not None for x in seq)
    return dict(clocks=len(seq), current=n, availability=n/len(seq) if seq else None)


def step_score(seq, old, new, deadline):
    sign = 1 if new > old else -1
    mid = [None if p is None else sign*(2*MICRO - (old+new)*p) >= 0 for p in seq]
    crossed = first_hit(mid)
    tail = seq[deadline:]
    return dict(**exposure(seq), half=crossed,
                late=None if len(seq) < deadline and not crossed else crossed is None or crossed > deadline,
                old_side=sum(x is False for x in mid),
                old_exact=sum(p*old == MICRO for p in seq if p),
                after=exposure(tail),
                old_side_after=sum(x is False for x in mid[deadline:]) if tail else None,
                old_exact_after=sum(p*old == MICRO for p in tail if p) if tail else None)


def stall_score(span, deadline):
    hit = first_hit(span)
    known = None not in span[:hit]
    if hit and hit <= deadline:
        late = False
    elif deadline > len(span) or None in span[:deadline]:
        late = None
    else:
        late = True
    return dict(first=hit, observed=known, reports=sum(x is not None for x in span), late=late)


def ramp_score(seq, truth, slope):
    errors = [(abs(MICRO/p-MICRO/t), t) for p,t in zip(seq, truth, strict=True) if p and t]
    result = dict(n=len(errors), eligible=sum(t is not None for t in truth), peak_ppm=None, lag_ms=None)
    if errors:
        result.update(peak_ppm=float(max(e*t for e,t in errors)*10**6/MICRO),
                      lag_ms=float(max(e for e,_ in errors)*1000/abs(slope)))
    return result


def label_scores(ranges, rates, stalls, truth):
    scores = []
    for a, b, line, (kind, *args) in ranges:
        row = dict(line=line, kind=kind, clocks=b-a, parameters=args)
        scores.append(row)
        if kind == "step":
            old, new, deadline = args
            if deadline > b-a:
                raise ValueError(f"trace line {line}: step deadline exceeds labeled span")
            row.update(double=new == 2*old, deadline=deadline)
            for name, seq in rates.items():
                row[name] = step_score(seq[a:b], old, new, deadline)
        elif kind == "stall":
            row["deadline"] = args[0]
            for name, flags in stalls.items():
                row[name] = stall_score(flags[a:b], args[0])
        else:
            joint = [t if p and q else None for t,p,q in
                     zip(truth[a:b],rates["external"][a:b],rates["library"][a:b],strict=True)]
            row["own"] = {}
            row["paired"] = {}
            for name, seq in rates.items():
                row["own"][name] = ramp_score(seq[a:b], truth[a:b], args[0])
                row["paired"][name] = ramp_score(seq[a:b], joint, args[0])
            for k in ("peak_ppm", "lag_ms"):
                x, y = row["paired"]["library"][k], row["paired"]["external"][k]
                row["added_"+k] = x-y if x is not None and y is not None else None
    return scores


def reference_scores(seq,ext,truth):
    rates = dict(external=ext, library=seq)
    grades = {k: grade(v,truth) for k,v in rates.items()}
    grades["no_worse"] = None
    if grades["library"]["current"] and grades["external"]["current"]:
        x, y = grades["library"], grades["external"]
        grades["no_worse"] = [x[k]*y["current"] <= y[k]*x["current"] for k in ("over_one","over_five")]
    grades["new_severe"] = sum(1 for p,q,t in zip(seq,ext,truth) if t and p and 100*abs(t-p)>5*p
                                and (not q or 100*abs(t-q)<=5*q))
    grades["old_no_worse"] = (grades["library"]["over_one"] <= grades["external"]["over_one"]
                              and grades["new_severe"] == 0)
    missing = [name for name in rates if not grades[name]["current"]]
    if missing:
        grades["old_no_worse"] = None
        grades["ungraded_reason"] = "no eligible readings for " + ", ".join(missing)
    return grades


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
    grades = reference_scores(seq,ext,truth)
    first = {k: first_hit(v) for k,v in rates.items()}
    first["equal"] = None if not any(first.values()) else first["external"] == first["library"]
    return dict(availability=cells, relative=distribution(deltas), episodes=recovery_rows,
                reference=grades if any(truth) else None, first=first,
                labels=label_scores(labeled_ranges(rows,marks), rates, stalls, truth),
                columns=["serial","availability","ppm","library_stall","external_stall",
                         "library_withdrawals","external_withdrawal"], rows=paired)

def self_test(score, exe):
    head = b"midi-clock 1 7 12 1250000\n"
    prefix = b"midi-capture 1 test 1 1\n"+head
    def header(data, kind="reading"):
        return f"midi-{kind} 1 {sha256(data).hexdigest()}\n".encode()

    trace = prefix + b"".join(f"{i+1} {i*20000000} 1 {i*20000000} {i*20000000} clock {i+1} {i+1}\n".encode()
                               for i in range(12))
    periods = ["-", "20000000", "-", "18000000", "42000000/2", "20000000"] + ["20000000"]*6
    truth = header(trace, "truth")
    ext = header(trace) + b"".join(f"7 {i+1} {p} {int(i==2)}\n".encode() for i,p in enumerate(periods))
    result = score(trace,exe,ext,truth+b"5 stall 2\n7 ramp -1000000\n")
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
        assert v["labels"][0]["library"]["late"] and v["labels"][1]["added_lag_ms"] < 0
        assert v["episodes"][0]["external"]["within_one_pct"] == 2
    # Replay the actual midpoint deadline on a planted tempo doubling.
    times = [i*20000000 if i < 16 else 300000000+(i-15)*10000000 for i in range(40)]
    jump = prefix + b"".join(f"{i+1} {t} 0 {t} {t} clock {i+1} {i+1}\n".encode() for i,t in enumerate(times))
    ideal = header(jump) + b"".join(f"7 {i+1} {20000000 if i<16 else 10000000} -\n".encode() for i in range(40))
    v = score(jump,exe,ideal,header(jump,"truth")+b"19 step 125000000 250000000 2")["epochs"][0]["paired"]["line_event"]
    assert v["availability"]["external_only"] == 1 and not v["first"]["equal"]
    step = v["labels"][0]
    assert step["double"] and step["deadline"] == 2 and step["library"]["late"]
    assert step["library"]["old_side_after"] > 0 and v["reference"]["new_severe"] > 0
    boundary = distribution([F(1,1000),F(-1,100),F(1,20)])
    assert [boundary[f"over_{p}_ppm"] for p in (1000,10000,50000)] == [2,1,0]
    # A timely crossing cannot hide a later return to the old value.
    fall = [(0,6,1,("step",100000000,99000000,3))]
    old, new = F(MICRO,100000000), F(MICRO,99000000)
    readings_by_side = dict(library=[old,old,new,old,None,new],external=[new]*6)
    event, = label_scores(fall, readings_by_side, {}, [])
    assert event["deadline"] == 3 and event["library"]["late"] is False
    assert event["library"]["old_exact_after"] == event["library"]["old_side_after"] == 1
    assert recovery([old,None,new,new])["within_one_pct"] is None
    assert recovery([old,old,new,new,new,new])["within_one_pct"] == 1
    assert grade([F(100)]*4, [F(i) for i in (99,101,95,105)])["conditional"] == [0.5,0]
    assert grade([None], [F(10)])["conditional"] is None
    assert stall_score([None,True],2) == dict(first=2,observed=False,reports=1,late=False)
    gap = head+b"0 0 clock 1 1\n20000000 20000000 clock 2 2\n60000000 60000000 clock 3 4\n80000000 80000000 clock 4 5"
    gap_ext = header(gap)+b"7 1 - -\n7 2 20000000 0\n7 4 - 0\n7 5 20000000 0"
    episode = score(gap,exe,gap_ext)["epochs"][0]["paired"]["line_event"]["episodes"][-1]
    assert (episode["line"],episode["reason"],episode["external"]["first"]) == (4,"gap_event_receipt",2)
    # Two generations can use the same serial. A stall on a poll aligns to
    # the next Clock, and a transport boundary with no Clocks stays empty.
    multi = head+b"0 - start 1 0\n0 0 clock 2 1\n20000000 20000000 clock 3 2\n500000001 - poll\n" \
                 b"520000000 520000000 clock 4 3\n530000000 - reopen 9\n0 - clock 1 1"
    other = header(multi)+b"7 1 - -\n7 2 20000000 0\n7 3 - 1\n9 1 - -"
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
            list(readings(bad,[(b"7",b"1"),(b"7",b"2"),(b"7",b"3"),(b"9",b"1")],sha256(multi).hexdigest()))
        except ValueError:
            continue
        raise AssertionError("invalid external file accepted")
    for bad in [b"1 stall 2",b"3 step 2 2 1",b"3 ramp 0",b"3 step 1",b"3 end\n3 end",b"4 stall 2\n3 end",
                b"3 stall",b"3 stall 0",b"3 step 1 2",b"3 step 1 2 0"]:
        try:
            labels(truth+bad,{3,4},sha256(trace).hexdigest())
        except ValueError:
            continue
        raise AssertionError("invalid truth file accepted")
    for bad in (header(trace),ext+b"7 13 - 0\n"):
        try:
            score(trace,exe,bad)
        except ValueError as e:
            assert "external line" in str(e)
        else:
            raise AssertionError("external length mismatch accepted")

    # Matching row keys alone cannot distinguish two takes.
    for wrong, side in [(header(jump)+ext.split(b"\n",1)[1],truth),
                        (ext,header(jump,"truth")), (ext,b"midi-truth 2\n")]:
        try:
            score(trace,exe,wrong,side)
        except ValueError as error:
            assert "line 1:" in str(error)
        else:
            raise AssertionError("header mismatch accepted")
    assert result["metadata"]["sha256"]["trace"] == sha256(trace).hexdigest()
    assert result["metadata"]["sha256"]["external"] == sha256(ext).hexdigest()
    pair = result["epochs"][0]["paired"]["line_event"]
    assert pair["rows"][3][2] == float(F(1000000,9))
    assert pair["rows"][4][2] == float(F(-1000000,21))
    assert pair["relative"]["n"] == 10 and pair["rows"][2][2] is None
    assert pair["reference"]["external"]["availability"] == 10/11
    ranks = distribution([F(i,1000000) for i in range(1,101)])
    assert [ranks[f"p{q}_ppm"] for q in (5,50,95,99)] == [5,50,95,99]
    settled = recovery([F(i) if i else None for i in [95,99,98,100,100,140,0,99,99,99]])
    assert settled == dict(first=1,settled_ns=100,within_one_pct=2)
    assert recovery([F(2)]*4+[None])["settled_ns"] == 2

    # Errors of 2% and 25%, with the severe reading unopposed.
    refs = [F(100)]*4
    baseline = [F(98),F(100),None,F(100)]
    graded = reference_scores([None,None,F(80),None],baseline,refs)
    assert graded["new_severe"] == 1 and not graded["old_no_worse"]
    assert graded["no_worse"] == [False,False]
    graded = reference_scores([F(98),None,None,None],baseline,refs)
    assert graded["no_worse"] == [False,True] and graded["new_severe"] == 0
    assert reference_scores(baseline,baseline,refs)["no_worse"] == [True,True]

    def at(bpm):
        return F(MICRO,bpm*1000000)
    # Exact midpoint at the deadline, missing near a stale return.
    speeds = [at(100),at(105),at(110),None,at(100)]
    # Use a 10% change for an integral midpoint.
    step = step_score(speeds,100000000,110000000,2)
    assert step["half"] == 2 and step["late"] is False
    assert step["after"] == dict(clocks=3,current=2,availability=2/3)
    assert step["old_side"] == 2 and step["old_side_after"] == step["old_exact_after"] == 1
    for side in ["external","library"]:
        rates = dict(external=speeds,library=speeds)
        rates[side] = [at(100)]*5
        change, = label_scores([(0,5,1,("step",100000000,105000000,2))],rates,{},[])
        assert change[side]["late"] and change[side]["old_exact_after"] == change[side]["old_side_after"] == 3
        assert change[side]["after"]["current"] == 3
    assert step_score([old],100000000,99000000,2)["late"] is None
    assert step_score([None]*5,100000000,99000000,2)["after"]["current"] == 0
    assert stall_score([False,True],2)["late"] is False
    assert stall_score([False,False,True],2)["late"] is True
    assert stall_score([False],2)["late"] is None
    assert stall_score([False,None,True],2)["late"] is None
    flags = dict(library=[False,True,False],external=[False,False,True])
    marked, = label_scores([(0,3,1,("stall",2))],{},flags,[])
    assert marked["library"]["late"] is False and marked["external"]["late"] is True
    ramp, = label_scores([(0,3,1,("ramp",-2000000))],
                         dict(library=[at(80),at(99),None],external=[None,at(100),at(70)]),{},[at(100)]*3)
    assert ramp["own"]["library"]["peak_ppm"] == 200000
    assert ramp["own"]["external"]["peak_ppm"] == 300000
    assert ramp["own"]["external"]["eligible"] == 3 and ramp["own"]["external"]["n"] == 2
    assert ramp["paired"]["library"]["n"] == 1
    assert ramp["paired"]["external"]["eligible"] == 1
    assert (ramp["added_peak_ppm"],ramp["added_lag_ms"]) == (10000,500)

    # References follow serial distance and cannot cross a transport boundary.
    from types import SimpleNamespace
    obs = [SimpleNamespace(line=i,kind=kind,ref=t,fields=[None]*4+[serial])
           for i,(kind,t,serial) in enumerate([("clock",1,1),("clock",41,3),("stop",None,0),
                                              ("clock",61,4),("clock",81,5)],1)]
    assert list(reference_periods(obs)) == [None,F(20),None,F(20)]
    spans = list(labeled_ranges(obs,{1:("stall",1),4:("ramp",1),5:("end",)}))
    assert spans == [(0,2,1,("stall",1)),(2,3,4,("ramp",1))]
    assert list(labeled_ranges(obs,{1:("stall",1)})) == [(0,2,1,("stall",1))]
    assert list(labeled_ranges(obs,{4:("ramp",1),5:("end",)})) == [(2,3,4,("ramp",1))]
    # Reject overlong input before parsing its individual fields.
    digest = sha256(trace).hexdigest()
    try:
        list(readings(header(trace)+b"7 1 "+b"1"*256+b" -", [(b"7",b"1")],digest))
    except ValueError as error:
        assert "line too long" in str(error)
    else:
        raise AssertionError("long external row accepted")
    try:
        labels(truth+b"3 stall "+b"1"*256,{3},digest)
    except ValueError as error:
        assert "line too long" in str(error)
    else:
        raise AssertionError("long truth row accepted")

    for absent in ("library", "external"):
        readings_by_side = dict(library=[old], external=[old])
        readings_by_side[absent] = [None]
        grades = reference_scores(readings_by_side["library"], readings_by_side["external"], [old])
        assert grades["old_no_worse"] is None and absent in grades["ungraded_reason"]
        assert grades[absent]["availability"] == 0
    assert step_score([None],100000000,99000000,1)["availability"] == 0
    assert step_score([old,old],100000000,99000000,2)["late"] is True
    both_late = dict(library=[old,old,new,new],external=[old,old,old,new])
    late, = label_scores([(0,4,1,("step",100000000,99000000,2))],both_late,{},[])
    assert late["library"]["late"] is True and late["external"]["late"] is True
    try:
        score(jump,exe,ideal,header(jump,"truth")+b"19 step 125000000 250000000 25")
    except ValueError as error:
        assert "step deadline exceeds" in str(error)
    else:
        raise AssertionError("step deadline beyond span accepted")
    assert stall_score([False,False,None],2)["late"] is True
    stalled, = label_scores([(0,3,1,("stall",3))],{},flags,[])
    assert stalled["deadline"] == 3 and stalled["external"]["late"] is False
    assert recovery(list(map(F,[1,2,3,4,5])))["settled_ns"] == 3.5

    original_truth = truth+b"5 stall 2\n7 ramp -1000000\n"
    assert result["metadata"]["sha256"]["truth"] == sha256(original_truth).hexdigest()
    raw = digest.encode()
    for altered in [raw.upper(),raw+b"0",raw[:-1]+(b"0" if raw[-1:] != b"0" else b"1")]:
        for side in ("external","truth"):
            try:
                if side == "external":
                    list(readings(header(trace).replace(raw,altered),[],digest))
                else:
                    labels(truth.replace(raw,altered),set(),digest)
            except ValueError as error:
                assert f"{side} line 1" in str(error)
            else:
                raise AssertionError("noncanonical trace digest accepted")
    try:
        score(trace.replace(b"\n",b"\r\n"),exe,ext)
    except ValueError as error:
        assert "external line 1" in str(error)
    else:
        raise AssertionError("trace bytes normalized before hashing")
