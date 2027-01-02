"""Noisy step table and conditional re-score. Use Python 3.10+ with -B."""
import argparse
import csv
import io
import subprocess
from collections import defaultdict
from pathlib import Path

from followup import HERE, draws, pct, save


def share(n, d):
    return round(100*n/d, 6) if d else "-"


def score(directory):
    for name in ("controls", "development", "reserved"):
        with (directory/f"admission-{name}.csv").open(encoding="ascii") as data:
            for r in csv.DictReader(data):
                out = dict(population=name, **{k:r[k] for k in ("case","bpm","amount","profile","variant")})
                n, missing, bad1, bad5, new5, half = (int(r[k]) for k in
                    ("n","missing","bad1","bad5","new5","half"))
                current = n-missing
                if r["variant"] == "base":
                    base = (current,bad1,bad5,half)
                    key = tuple(out.values())[:-1]
                assert key == tuple(out.values())[:-1]
                count, low, high, hit = base
                out.update(n=n, missing=missing, available_pct=share(current,n),
                           bad1=bad1, bad5=bad5, bad1_current_pct=share(bad1,current),
                           bad5_current_pct=share(bad5,current), new5=new5,
                           old_a_fail=int(bad1>low or new5>0),
                           worse1=int(bad1*count>low*current) if count and current else "-",
                           worse5=int(bad5*count>high*current) if count and current else "-")
                # A crossing time alone cannot distinguish a held old value
                # from a noisy later reversal. Keep this diagnostic separate.
                if r["case"].startswith("step") and hit:
                    deadline = hit + (2 if abs(int(r["amount"])) == 1 else 1)
                    out.update(deadline=deadline,half=half,late=int(not half or half>deadline))
                else:
                    out.update(deadline="-",half="-",late="-")
                yield out


def steps(exe, seed):
    raw=subprocess.run([exe],input=b"".join(draws(seed)),stdout=subprocess.PIPE,check=True)
    groups=defaultdict(list)
    for row in csv.reader(io.StringIO(raw.stdout.decode("ascii"))):
        rows=groups[tuple(row[:4])]
        assert len(rows)==int(row[4])
        rows.append(list(map(int,row[5:])))
    assert len(groups)==84
    for key,rows in groups.items():
        assert len(rows)==500
        out=dict(zip(("noise","us","step_pct","profile"),key,strict=True),first_seed=seed)
        missing,bad1,bad5,half,settle,gaps,low,high,fade=zip(*rows,strict=True)
        for label,values in (("half",half),("settle",settle)):
            hits=[i for i in values if i]
            out[label+"_miss"]=500-len(hits)
            for q in (50,95):
                out[f"{label}_p{q}"]=pct(hits,q) if hits else "-"
        out["recross24"]=sum(fade)
        for k,m,a,b in ((24,gaps,low,high),(671,missing,bad1,bad5)):
            current=k*500-sum(m)
            out[f"current{k}"]=current
            out[f"available_pct{k}"]=share(current,k*500)
            for limit,errors in ((1,a),(5,b)):
                assert sum(errors)<=current
                out[f"bad{limit}_{k}"]=sum(errors)
                out[f"bad{limit}_current_pct{k}"]=share(sum(errors),current)
        yield out


if __name__ == "__main__":
    parser=argparse.ArgumentParser()
    parser.add_argument("exe",type=Path)
    parser.add_argument("--write",action="store_true")
    args=parser.parse_args()
    save("conditional",list(score(HERE)),args.write)
    save("step-results",[r for seed in (0,10000) for r in steps(args.exe.resolve(),seed)],args.write)
