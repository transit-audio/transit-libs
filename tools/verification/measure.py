"""Compare the public APIs with the pre-change meter and single-channel filter."""
import os
import re
from pathlib import Path
import tempfile

from run import HERE, libraries, run

BASE = "c93cac5638ff6eb2ce878d11e4a26b661e1af127"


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
    exe = directory / ("measure.exe" if os.name == "nt" else "measure")
    run(*compiler, HERE / "measure.rs", "-Dwarnings", f"--emit=asm={directory / 'measure.s'},link={exe}",
        "--extern", f"prior={prior}",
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


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp:
        executable = build(Path(tmp))
        print("ns per channel-sample (biquad) or frame (loudness), min median MAD")
        print(run(executable).stdout)
        report(Path(tmp))
