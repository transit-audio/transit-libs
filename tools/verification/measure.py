"""Compare the public APIs with the pre-change meter and single-channel filter."""
import argparse
import os
import platform
import re
from pathlib import Path
import tempfile

from run import HERE, libraries, run

BASE = "c93cac5638ff6eb2ce878d11e4a26b661e1af127"


PADDING_BASE = "272f8611ad48f37ecce5575cd1ba1071b33871d8"


def build(directory):
    version = run("rustc", "-vV").stdout
    host = next(line.split()[1] for line in version.splitlines() if line.startswith("host:"))
    print(version.strip(), flush=True)
    artifacts, search = libraries(directory, host, "release", ["--emit=asm"])
    source = directory / "prior.rs"
    source.write_text(run("git", "show", f"{BASE}:crates/audio/loudness/src/lib.rs").stdout, encoding="utf8")
    compiler = ["rustc", "--edition=2024", "--target", host, "-O", "-Csymbol-mangling-version=v0", *search]
    prior = directory / "libprior.rlib"
    run(*compiler, "--crate-type=lib", source, "-o", prior,
        "--extern", f"transit_math_portable={artifacts['transit_math_portable']}")
    dense = directory / "dense.rs"
    dense.write_text(run("git", "show", f"{PADDING_BASE}:crates/audio/loudness/src/lib.rs").stdout, encoding="utf8")
    original = directory / "libdense.rlib"
    run(*compiler, "--crate-type=lib", dense, "-o", original,
        "--extern", f"transit_math_portable={artifacts['transit_math_portable']}")
    table = directory / "original_table.rs"
    table.write_text(run("git", "show", "66c088123d1899181d31a3a4be59729066bc3c2f:crates/audio/resample/src/table.rs").stdout,
                     encoding="utf8")
    original_table = directory / "liboriginal_table.rlib"
    run(*compiler, "--crate-type=lib", table, "-o", original_table,
        "--extern", f"transit_math_portable={artifacts['transit_math_portable']}")
    exe = directory / ("measure.exe" if os.name == "nt" else "measure")
    run(*compiler, HERE / "measure.rs", "-Dwarnings", f"--emit=asm={directory / 'measure.s'},link={exe}",
        "--extern", f"original_table={original_table}",
        "--extern", f"transit_audio_resample={artifacts['transit_audio_resample']}",
        "--extern", f"prior={prior}", "--extern", f"dense={original}",
        "--extern", f"transit_audio_loudness={artifacts['transit_audio_loudness']}",
        "--extern", f"transit_audio_biquad={artifacts['transit_audio_biquad']}")
    return exe


def instructions(path, symbol):
    # Restrict evidence to the named loop in the measured build. An
    # instruction elsewhere in the executable says nothing about this loop.
    text = path.read_text(encoding="utf8")
    label = re.search(rf"(?m)^_+\w*{symbol}\w*:", text)
    if not label:
        raise ValueError(f"missing assembly for {symbol}")
    return re.split(r"(?m)^\s*\.(?:cfi_endproc|seh_endproc|section)\b", text[label.end():], 1)[0]


def report(directory):
    biquad, = directory.rglob("*transit_audio_biquad*.s")
    block = instructions(biquad, "8run_four")
    meter = instructions(directory / "measure.s", "7currentKj4_")
    six = instructions(directory / "measure.s", "7currentKj6_")
    # Diagnostic only. Scalar adds in the final reduction also count here.
    adds = re.findall(r"(?m)^\s*(v?add[sp]d|fadd(?:\.2d)?)[ \t]+([^\n]+)", six)
    print("loudness six-channel adds (static, includes reduction):", adds)
    # Both GNU and Apple ARM syntax, plus x86 AT&T syntax.
    for name, body, operation, lanes in [
        ("biquad", block, "mulps", "4s"), ("loudness", meter, "addpd", "2d")
    ]:
        arm = "fmul" if name == "biquad" else "fadd"
        pattern = rf"(?m)^\s*(?:v?{operation}\b|{arm}(?:\.{lanes}\b|\s+v\d+\.{lanes}\b))"
        count = len(re.findall(pattern, body))
        print(f"{name} four-channel loop: {count} packed {operation} or {arm}.{lanes} instructions")
        if not count:
            raise ValueError(f"review {name} code generation before claiming acceleration")


def cpu_times():
    if platform.system() == "Linux":
        # Exclude guest counters already accounted for in user and nice.
        ticks = list(map(int, Path("/proc/stat").read_text().splitlines()[0].split()[1:9]))
        return ticks[3] + ticks[4], sum(ticks)
    if os.name == "nt":
        import ctypes
        idle, kernel, user = (ctypes.c_uint64() for _ in range(3))
        if not ctypes.windll.kernel32.GetSystemTimes(
                ctypes.byref(idle), ctypes.byref(kernel), ctypes.byref(user)):
            raise ctypes.WinError()
        return idle.value, kernel.value + user.value
    return None


def timed_run(executable, *args):
    before = cpu_times()
    result = run(executable, *args)
    after = cpu_times()
    if before and after and after[1] > before[1]:
        idle = (after[0] - before[0]) / (after[1] - before[1])
        print(f"system CPU busy during run (includes benchmark): {1 - idle:.1%}")
    else:
        print("system CPU busy unavailable")
    print(result.stdout)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--placement", action="store_true", help="sweep all 512 eight-byte offsets modulo 4096")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as tmp:
        executable = build(Path(tmp))
        print("ns per channel-sample (biquad) or frame (loudness) or table (sinc), min median MAD")
        print("new/base is the dimensionless within-pair ratio")
        timed_run(executable, *(["--placement"] if args.placement else []))
        report(Path(tmp))
