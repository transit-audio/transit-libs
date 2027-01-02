"""Score a private MIDI Clock capture offline. See docs/capture.md."""
import argparse
import hashlib
import json
import math
import re
import subprocess
import sys
from bisect import bisect_left
from collections import Counter
from dataclasses import dataclass
from fractions import Fraction as F
from pathlib import Path
from statistics import median

from characterize import PROFILES
import paired

WIRE = {"clock", "start", "stop", "continue", "position"}
UNIT = 2_500_000_000


@dataclass(frozen=True)
class Item:
    line: int
    fields: list[str]
    receipt: int
    event: int | None
    group: int | None
    ref: int | None
    uncertainty: int | None

    @property
    def kind(self):
        return self.fields[2]


def check(ok, line, reason):
    if not ok:
        raise ValueError(f"line {line}: {reason}")


def number(s, n):
    if s == "-":
        return None
    check(re.fullmatch("0|[1-9][0-9]{0,19}", s) and int(s) < 2**64, n, "invalid u64")
    return int(s)


def replay(exe, header, items, shift, receipt=False):
    lines = [header]
    for r in items:
        fields = r.fields.copy()
        if receipt and r.kind == "clock":
            fields[1] = "-"
        lines.append(" ".join(fields))
    data = ("\n".join(lines)+"\n").encode("ascii")
    p = subprocess.run([exe], input=data, capture_output=True)
    if p.returncode:
        message = p.stderr.decode(errors="replace").strip()
        raise ValueError(re.sub(r"line (\d+):", lambda m: f"line {int(m[1])+shift}:", message))
    for i, (line, result) in enumerate(zip(lines, p.stdout.decode("ascii").splitlines(), strict=True)):
        original, report = result.split(" | ")
        check(original == line, i+1+shift, "replay echo mismatch")
        if i:
            yield dict(field.split("=") for field in report.split())


def parse(data, exe):
    lines = []
    chunks = data.split(b"\n")
    for n, b in enumerate(chunks, 1):
        ended = n < len(chunks)
        if not ended and not b:
            break
        size = len(b)+int(ended)
        if ended:
            b = b.removesuffix(b"\r")
        check(size <= 320 and b and all(32 <= x <= 126 for x in b), n, "invalid record")
        lines.append((b.decode("ascii"),size))
    check(lines, 1, "missing trace")
    meta = {}
    envelope = lines[0][0].split(" ")[0] == "midi-capture"
    if envelope:
        fields = lines.pop(0)[0].split(" ")
        check(len(fields)==5 and fields[1]=="1" and re.fullmatch("[a-zA-Z0-9_.-]{1,64}",fields[2]),
              1,"invalid envelope")
        meta = dict(backend=fields[2],event_quantum_ns=number(fields[3],1),receipt_quantum_ns=number(fields[4],1))
        check(0 not in meta.values(),1,"zero quantum")
    offset = int(envelope)
    check(lines and lines[0][1]<=256,1+offset,"missing or long v1 header")
    header = lines.pop(0)[0]
    items = []
    prior = None
    for n,(s,size) in enumerate(lines,2+offset):
        f = s.split(" ")
        group = ref = uncertainty = None
        if envelope:
            check(len(f)>=6,n,"missing prefix or message")
            group,ref,uncertainty = (number(x,n) for x in f[:3])
            size -= sum(len(x)+1 for x in f[:3])
            f=f[3:]
        check(size<=256 and len(f)>=3,n,"invalid v1 record")
        at = number(f[0],n)
        check(at is not None,n,"missing receipt")
        r=Item(n,f,at,number(f[1],n),group,ref,uncertainty)
        check((ref is None)==(uncertainty is None) and (ref is None or r.kind=="clock"),
              n,"invalid reference pair")
        if r.kind in WIRE:
            if prior is not None:
                check((group is None)==(prior.group is None),n,"mixed group modes")
                if group is not None:
                    check(group>prior.group or (group==prior.group and at==prior.receipt),n,"invalid group")
            prior=r
        else:
            check(group is None,n,"group on non-message")
            if r.kind=="reopen":
                prior=None
        items.append(r)
    # Validate user settings and all source transitions before replacing settings.
    for _ in replay(exe,header,items,offset):
        pass
    return meta,header.split(" ")[2],items,offset


def stats(values):
    a = sorted(values)
    if not a:
        return {"n":0}
    n=len(a)
    total=sum(a)
    return dict(n=n,mean=total/n,sd=math.sqrt(n*sum(x*x for x in a)-total*total)/n,
                minimum=a[0],maximum=a[-1],worst_abs=max(abs(a[0]),abs(a[-1])),
                **{f"p{q}":a[(n*q-1)//100] for q in (5,50,95,99)})


def fit(pairs):
    if not pairs:
        return None
    x0=pairs[0][0]
    x=[a-x0 for a,_ in pairs]
    y=[b-a for a,b in pairs]
    n=len(x)
    sx,sy=sum(x),sum(y)
    den=n*sum(a*a for a in x)-sx*sx
    if not den:
        return dict(offset_mean_ns=sy/n,drift_ppm=None,n=n)
    slope=F(n*sum(a*b for a,b in zip(x,y))-sx*sy,den)
    intercept=(sy-slope*sx)/n
    residuals=[round(b-intercept-a*slope) for a,b in zip(x,y)]
    return dict(origin_event_ns=x0,offset_ns=float(intercept),drift_ppm=float(slope*10**6),
                residual_ns=stats(residuals),n=n)


def stamps(rows,field):
    delta=[]
    ties=[]
    gaps=[]
    since=None
    last=None
    index=0
    for r in rows:
        if r.kind in ("start","stop","continue","loss","cut"):
            last=since=None
        if r.kind!="clock":
            continue
        index+=1
        t=getattr(r,field)
        if last is not None and t is not None:
            dt=t-last
            delta.append(dt)
            if dt==0:
                ties.append((index,r.line,None if since is None else index-since))
                since=index
            if dt>0:
                gaps.append((r.line,dt))
        if t is None:
            since=None
        last=t
    period=median([d for _,d in gaps]) if gaps else None
    inferred=[]
    if period:
        for line,dt in gaps:
            multiple=round(dt/period)
            if multiple>=2 and abs(dt-multiple*period)<=period/4:
                inferred.append((line,multiple-1))
    return dict(interval_ns=stats(delta),min_nonzero_ns=min((abs(v) for v in delta if v),default=None),
                rollbacks=sum(x<0 for x in delta),mod_ms=Counter(x%1_000_000 for x in delta),
                ties=ties,median_positive_bpm=UNIT/period if period else None,inferred_omissions=inferred)


def describe(rows):
    wire=[r for r in rows if r.kind in WIRE]
    group_counts=Counter(r.group if r.group is not None else r.receipt for r in wire)
    clocks=[r for r in wire if r.kind=="clock"]
    times=[r.receipt for r in clocks]
    transport=[]
    for r in wire:
        if r.kind!="clock":
            j=bisect_left(times,r.receipt)
            near=min(clocks[max(0,j-1):j+1],key=lambda c:abs(c.receipt-r.receipt),default=None)
            transport.append(dict(line=r.line,kind=r.kind,clock_line=near.line if near else None,
                                  delta_ns=r.receipt-near.receipt if near else None))
    return dict(clocks=len(clocks),unstamped=sum(r.event is None for r in clocks),
                groups="explicit" if wire and wire[0].group is not None else "inferred",
                messages_per_group=Counter(group_counts.values()),transport=transport,
                receipt=stamps(rows,"receipt"),event=stamps(rows,"event"),
                mapping=fit([(r.event,r.receipt) for r in clocks if r.event is not None]))


def cause(r,v):
    if r.kind!="clock":
        return {"loss":"loss","cut":"loss","reopen":"reopen","continue":"continue-or-expiry"}.get(r.kind,"expiry")
    status=int(v["words"].split(",")[11])>>23
    for bit,label in ((17,"floor"),(18,"inconsistent"),(13,"pending-step"),(16,"range"),
                      (19,"quarantine"),(9,"prior-expiry"),(7,"rollback")):
        if status & (1<<bit):
            return label
    return "age-or-warmup"


def reference(r,prev,rate,phase):
    if r.ref is None:
        return None
    out=dict(instant_ns=r.ref,uncertainty_ns=r.uncertainty)
    if phase!="-":
        serial,t=map(int,phase.split(","))
        if serial==int(r.fields[4]):
            out["position_error_ns"]=t-r.ref
    if prev is not None and prev.ref is not None:
        h=int(r.fields[4])-int(prev.fields[4])
        check(r.ref>prev.ref,r.line,"non-increasing reference")
        ideal=F(r.ref-prev.ref,h)
        out.update(reference_period_ns=float(ideal),
                   period_uncertainty_ns=float(F(r.uncertainty+prev.uncertainty,h)))
        if rate is not None:
            out["period_error_ns"]=float(rate-ideal)
    return out


def series(rows,reports,exact=None):
    table=[]
    withdrawals=[]
    stalls=[]
    current=False
    first=None
    previous=None
    valid=0
    for r,v in zip(rows,reports,strict=True):
        choice=v["choice"].split(",")
        available=choice[0]=="current"
        if current and not available:
            withdrawals.append((r.line,cause(r,v)))
        if v["stall"]!="-":
            stalls.append((r.line,*map(int,v["stall"].split(","))))
        current=available
        if r.kind in ("start","stop","continue","cut","loss","reopen"):
            previous=None
        if r.kind!="clock":
            continue
        if available:
            valid+=1
            if first is None:
                first=dict(line=r.line,clock=len(table)+1,receipt_ns=r.receipt)
        period=F(int(choice[1]),int(choice[2])) if available else None
        if exact is not None:
            exact.append(period)
        table.append(dict(line=r.line,serial=int(r.fields[4]),receipt_ns=r.receipt,event_ns=r.event,
                          status=choice[0],period_ns=float(period) if available else None,
                          bpm=float(UNIT/period) if available else None,
                          reference=reference(r,previous,period,v["phase"])))
        previous=r
    return dict(first=first,current=valid,total=len(table),
                available_pct=100*valid/len(table) if table else None,
                withdrawals=withdrawals,stalls=stalls,periods=table)


def external_series(rows, readings):
    periods=[]
    flags=[]
    table=[]
    withdrawals=[]
    stalls=[]
    previous=first=None
    valid=0
    for r in rows:
        if r.kind in ("start","stop","continue","cut","loss"):
            previous=None
        if r.kind!="clock":
            continue
        period,flag=next(readings)
        if periods and periods[-1] and not period:
            withdrawals.append((r.line,"unavailable"))
        if flag:
            stalls.append((r.line,None,None))
        periods.append(period)
        flags.append(flag)
        if period:
            valid+=1
            if first is None:
                first=dict(line=r.line,clock=len(periods),receipt_ns=r.receipt)
        table.append(dict(line=r.line,serial=int(r.fields[4]),receipt_ns=r.receipt,event_ns=r.event,
                          status="current" if period else "unavailable",stalled=flag,
                          period_ns=float(period) if period else None,bpm=float(UNIT/period) if period else None,
                          reference=reference(r,previous,period,"-")))
        previous=r
    return (periods,flags),dict(first=first,current=valid,total=len(table),
                available_pct=100*valid/len(table) if table else None,
                withdrawals=withdrawals,stalls=stalls,periods=table)


def score(data,exe,external=None,truth=None):
    meta,generation,items,shift=parse(data,exe)
    ranges=[]
    start=0
    for i,r in enumerate(items):
        if r.kind=="reopen":
            ranges.append((generation,start,i+1))
            generation=r.fields[3]
            start=i+1
    ranges.append((generation,start,len(items)))
    result=[dict(generation=int(g),observed=describe(items[a:b]),replay={}) for g,a,b in ranges]
    initial=ranges[0][0]
    check(truth is None or external is not None,1,"truth requires external readings")
    if external is not None:
        keys=((g.encode(),r.fields[4].encode()) for g,a,b in ranges for r in items[a:b] if r.kind=="clock")
        digest=hashlib.sha256(data).hexdigest()
        meta["sha256"]={"trace":digest,"external":hashlib.sha256(external).hexdigest()}
        readings=paired.readings(external,keys,digest)
        marks={}
        if truth is not None:
            meta["sha256"]["truth"]=hashlib.sha256(truth).hexdigest()
            marks=paired.labels(truth,{r.line for r in items if r.kind=="clock"},digest)
        outside=[]
        for section,(_,a,b) in zip(result,ranges):
            # Exhaustion must report a missing external row, even at the last Clock.
            observed,section["external"]=external_series(items[a:b],readings)
            outside.append(observed)
            section["paired"]={}
        next(readings,None)
    for name,options in PROFILES.items():
        for use_receipt in (False,True):
            reports=replay(exe,f"midi-clock 1 {initial} 12 1250000"+options,items,shift,use_receipt)
            key=name+("_receipt" if use_receipt else "_event")
            for j,(section,(_,a,b)) in enumerate(zip(result,ranges)):
                exact=[] if external is not None else None
                view=series(items[a:b],(next(reports) for _ in range(b-a)),exact)
                section["replay"][key]=view
                if external is not None:
                    section["paired"][key]=paired.compare(section,items[a:b],outside[j],exact,view,marks)
            assert next(reports,None) is None
    return dict(metadata=meta,epochs=result)


def self_test(exe):
    head="midi-clock 1 7 12 1250000\n"
    prefix="midi-capture 1 winmm 1000000 1\n"+head
    rows=["1 - - 0 - start 1 0"]
    for i in range(32):
        t=i*20_000_000
        rows.append(f"{i+2} {t} 50 {t+10000+2000*i} {t} clock {i+2} {i+1}")
    def read(text):
        return score(text.encode(),exe)["epochs"][0]
    example=read(prefix+"\n".join(rows))
    obs=example["observed"]
    assert obs["event"]["min_nonzero_ns"]==20_000_000
    assert obs["mapping"]["drift_ppm"]==100 and obs["mapping"]["offset_ns"]==10000
    assert obs["mapping"]["residual_ns"]["maximum"]==0
    assert obs["receipt"]["mod_ms"]=={2000:31}
    assert obs["transport"][0]["delta_ns"]==-10000
    assert obs["messages_per_group"]=={1:33}
    event=example["replay"]["line_event"]
    assert event["current"]==31 and event["first"]["clock"]==2
    assert event["periods"][1]["reference"]["period_error_ns"]==0
    late=example["replay"]["trigger_receipt"]["periods"][1]["reference"]
    assert (late["period_error_ns"],late["period_uncertainty_ns"],late["position_error_ns"])==(2000,100,12000)
    batch=read(head+"".join(f"{i//2*40000000} - clock {i+1} {i+1}\n" for i in range(12)))
    assert batch["observed"]["messages_per_group"]=={2:6}
    assert batch["observed"]["receipt"]["ties"][1]==(4,5,2)
    assert batch["replay"]["line_event"]["current"]==0
    gap=read(head+"0 0 clock 1 1\n20000000 20000000 clock 2 2\n60000000 60000000 clock 3 4\n80000000 80000000 clock 4 5")
    assert gap["observed"]["event"]["inferred_omissions"]==[(4,1)]
    paused=read(head+"0 - start 1 0\n0 - clock 2 1\n20000000 - clock 3 2\n500000001 - poll\n500000002 - reopen 8")
    assert paused["replay"]["line_event"]["stalls"]==[(5,500000001,2)]
    assert paused["replay"]["line_event"]["withdrawals"]==[(5,"expiry")]
    split=read(prefix+"1 - - 0 0 clock 1 1\n2 - - 0 0 clock 2 2\n2 - - 0 - stop 3 2")
    assert split["observed"]["messages_per_group"]=={1:1,2:1}
    assert split["observed"]["event"]["interval_ns"]["minimum"]==0
    assert split["observed"]["mapping"]["drift_ppm"] is None
    marked=read(prefix+"- 0 50 0 0 clock 1 1\n- 40000000 80 40000000 40000000 clock 2 3")
    ref=marked["replay"]["line_event"]["periods"][1]["reference"]
    assert (ref["period_uncertainty_ns"],ref["period_error_ns"])==(65,0)
    assert read(head)["replay"]["line_event"]["available_pct"] is None
    for text in (prefix.replace(" 1 winmm"," 2 winmm"),prefix+"1 100 - 0 - clock 1 1",
                 prefix+"1 - - 0 - poll",prefix+"1 - - 0 - clock 1 1\n1 - - 1 - clock 2 2",
                 prefix+"- - - 0 - clock 1 1\n1 - - 1 - clock 2 2",head+"0 - clock 1 01"):
        try:
            read(text)
        except ValueError as e:
            assert "line " in str(e)
        else:
            raise AssertionError("malformed capture accepted")
    paired.self_test(score,exe)
    print("capture tests passed")


if __name__=="__main__":
    parser=argparse.ArgumentParser()
    parser.add_argument("--exe",required=True,type=Path)
    arg=parser.add_mutually_exclusive_group(required=True)
    arg.add_argument("--trace",type=Path)
    arg.add_argument("--self-test",action="store_true")
    parser.add_argument("--external",type=Path)
    parser.add_argument("--truth",type=Path)
    args=parser.parse_args()
    try:
        if args.self_test:
            if args.external or args.truth:
                parser.error("external comparisons require --trace")
            self_test(args.exe.resolve())
        else:
            result=score(args.trace.read_bytes(),args.exe.resolve(),
                         args.external.read_bytes() if args.external else None,
                         args.truth.read_bytes() if args.truth else None)
            json.dump(result,sys.stdout,allow_nan=False)
            print()
    except (OSError,ValueError) as error:
        parser.error(str(error))
