"""Build the isolated power study using the locked portable backend."""
import hashlib
import os
from pathlib import Path
import platform
import sys

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
import run as dsp

dsp.PACKAGES = ["transit-math-portable"]
host = dsp.run("rustc", "-vV").stdout.split("host: ")[1].splitlines()[0]
arch = host.split("-")[0]
root = dsp.ROOT / "target" / "power" / host

def build(name, mode, flags):
    folder = root / ("follow-"+name if "--follow" in sys.argv else "pair-"+name if "--pair" in sys.argv else name)
    artifacts, search = dsp.libraries(folder, host, mode, flags)
    exe = folder / ("probe.exe" if os.name == "nt" else "probe")
    lib = artifacts["transit_math_portable"]
    dsp.run("rustc", "--edition=2024", "--target", host, HERE / "main.rs",
            "-Dwarnings", "-o", exe, *flags, *search, "--extern",
            f"transit_math_portable={lib}", "-Copt-level=" + ("3" if mode == "release" else "0"))
    return exe

def main():
    if platform.machine().lower().replace("amd64","x86_64").replace("arm64","aarch64") != arch:
        sys.exit("host mismatch")
    if platform.system()=="Darwin" and dsp.run("sysctl","-in","sysctl.proc_translated").stdout.strip()=="1":
        sys.exit("translated execution")
    print(host,dsp.run("rustc","-V").stdout,flush=True)
    follow = "--follow" in sys.argv
    pair = "--pair" in sys.argv
    reference = None
    for name,mode,flags in [("base","release",[]),("debug","debug",[]),
                             ("tuned","release",["-C","target-feature="+dsp.FEATURES[arch]])]:
        exe=build(name,mode,flags)
        if name=="base":
            cpu=dsp.run(exe,"cpu").stdout.strip()
            print(cpu,flush=True)
            if "false" in cpu: sys.exit("feature missing")
        trace=dsp.run(exe,"follow-trace" if follow else "pair-trace" if pair else "trace").stdout
        if reference is not None:
            dsp.compare(reference,trace,name)
        reference=trace
        (exe.parent/"trace.txt").write_text(trace,encoding="ascii")
        digest=hashlib.sha256(trace.encode()).hexdigest()
        print(name,digest,flush=True)
        if follow and digest != "1438193f04bd8e6e3e92d40f72816573338ba75ebbe9fc758d5be002b7e2c9cf":
            sys.exit("follow-up differs from Windows x64 baseline")
        if pair and digest != "a1e6a3abb10095743801b982712c600fa2f5867aee1ce5fd79ae4fc0025e2dc6":
            sys.exit("pair differs from Windows x64 baseline")
        if not follow and not pair and digest != "dcb0e84a3a74c14cbf75af82ba704e3a2d9ddc24403eafed88375e455763b212":
            sys.exit("trace differs from Windows x64 baseline")
        if mode=="release":
            print(dsp.run(exe,"sweep").stdout,flush=True)
            times=dsp.run(exe,"follow-cost" if follow else "pair-cost" if pair else "bench").stdout
            print(times,flush=True)
            (exe.parent/"times.txt").write_text(times,encoding="ascii")

if __name__=="__main__": main()
