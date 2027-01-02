"""Repository and extraction checks. Run with Python 3.12+ from the root."""
import hashlib
import json
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import tomllib

import credits
import dependency_graph

PORTABLE = "transit-math-portable"
FFT = "transit-math-fft"
GAIN = "transit-audio-gain"
READER = "transit-audio-resample"
MUSICAL = "transit-time-musical"
DEVICE_CLOCK = "transit-time-device-clock"
TIMECODE = "transit-time-timecode"
SMOOTHING = "transit-audio-smoothing"
BIQUAD = "transit-audio-biquad"
LOUDNESS = "transit-audio-loudness"
PCM = "transit-audio-pcm"
CLOCK = "transit-midi-clock"
RATE_MAP = "transit-time-rate-map"
SMF = "transit-midi-file"
NOTES = "transit-midi-notes"
PEAK = "transit-audio-peak"
AIFF = "transit-audio-file-aiff"
FLAC = "transit-audio-file-flac"
WAV = "transit-audio-file-wav"
DELAY = "transit-audio-delay"
PUBLISH = "transit-realtime-publish"
STANDALONE = {PUBLISH, RATE_MAP, CLOCK, SMF, WAV, DELAY, PEAK, NOTES, TIMECODE, MUSICAL, DEVICE_CLOCK, SMOOTHING, BIQUAD, PCM}
PACKAGES = {PEAK: Path("crates/audio/peak"),
            "transit-audio-pan": Path("crates/audio/pan"),
            AIFF: Path("crates/audio/file/aiff"),
            DELAY: Path("crates/audio/delay"),
            PUBLISH: Path("crates/realtime/publish"),
            FLAC: Path("crates/audio/file/flac"),
            WAV: Path("crates/audio/file/wav"),
            CLOCK: Path("crates/midi/clock"),
            SMF: Path("crates/midi/file"),
            RATE_MAP: Path("crates/time/rate-map"),
            NOTES: Path("crates/midi/notes"),
            MUSICAL: Path("crates/time/musical"),
            DEVICE_CLOCK: Path("crates/time/device-clock"),
            TIMECODE: Path("crates/time/timecode"),
            SMOOTHING: Path("crates/audio/smoothing"), BIQUAD: Path("crates/audio/biquad"),
            LOUDNESS: Path("crates/audio/loudness"), PCM: Path("crates/audio/pcm"),
            PORTABLE: Path("crates/math/portable"), FFT: Path("crates/math/fft"),
            GAIN: Path("crates/audio/gain"), READER: Path("crates/audio/resample")}
NOTICES = ("NOTICE", "LICENSE-MIT", "LICENSE-APACHE")
SOURCE = json.loads(Path("docs/migrations/source.json").read_text())
MATH = (r"sin_cos|sin|cos|tan|asin|acos|atan2?|sinh|cosh|tanh|asinh|acosh|atanh|"
        r"exp2?|exp_m1|ln|ln_1p|log(?:2|10)?|pow[if]?|sqrt|cbrt|hypot|"
        r"floor|ceil|round(?:_ties_even)?|trunc|fract|mul_add|recip")


def require(ok, context):
    if not ok:
        raise ValueError(context)


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def rust(code, package, filename):
    # Conservative lexical checks. Review aliases, macros and generated code manually.
    code = re.sub(r"//[^\n]*|/\*.*?\*/", " ", code, flags=re.S)
    code = re.sub(r"\s*(::|\.)\s*", r"\1", code)
    if package == MUSICAL and filename == "lib.rs":
        code = code.replace("extern crate alloc;", "", 1).replace("use alloc::vec::Vec;", "", 1)
    if package == PUBLISH and filename == "protocol.rs":
        code = code.replace("extern crate alloc;", "", 1).replace("use alloc::sync::Arc;", "", 1)
    if package == PORTABLE and filename in ("f32.rs", "f64.rs"):
        width = filename.removesuffix(".rs")
        suffix = "f" if width == "f32" else ""
        fused = "pub fn mul_add(x: {0}, a: {0}, b: {0}) -> {0} {{ libm::fma{1}(x, a, b) }}"
        wrapper = fused.format(width, suffix)
        code = " ".join(code.split())
        require(code.count(wrapper) == 1, f"explicit fusion changed in {filename}")
        code = code.replace(wrapper, "")
    else:
        require(not re.search(r"\blibm\b", code), "backend bypass")
    patterns = [
        rf"(?:\.|\bf(?:32|64)::)(?:{MATH})\b",
        r"\b(?:mul_add|fma[f]?|rustfft|realfft|std|alloc|unsafe|asm|global_asm|"
        r"include|include_bytes|OUT_DIR|target_feature|algebraic_\w+|\w+_fast)\b",
        r"\b(?:FADER|TRIM|CLIP)_CAP_DB\b",
    ]
    if package != GAIN:
        patterns.append(r"\b(?:DB_TO_LOG2|LOG2_TO_DB)(?:_F64)?\b")
    for pattern in patterns:
        found = re.search(pattern, code)
        require(not found, f"{package}/{filename}: review {found and found.group()}")


def edges(pkg):
    name = pkg["name"]
    if name in STANDALONE:
        require(not pkg["dependencies"], f"{name} must remain dependency-free")
        return
    expected = "libm" if name == PORTABLE else PCM if name in (AIFF, FLAC) else PORTABLE
    deps = pkg["dependencies"]
    dev = {d["name"]: d["req"] for d in deps if d["kind"] == "dev"}
    expected_dev = {"stats_alloc": "^0.1.10"} if name in (FFT, READER) else {}
    if name == FFT:
        expected_dev["rustfft"] = "^6.4.1"
    require(dev == expected_dev, f"{name} development dependencies")
    require(len(deps) == len(dev) + 1, f"{name} dependency count")
    for d in deps:
        require(not any(d.get(k) for k in ("optional", "target", "features", "rename", "registry"))
                and d["uses_default_features"], d)
        if d["kind"] == "dev":
            require(d["source"] == "registry+https://github.com/rust-lang/crates.io-index", d)
            continue
        require(d["kind"] is None and d["name"] == expected, d)
        if expected == "libm":
            require(d["req"] == "=0.2.16" and
                    d["source"] == "registry+https://github.com/rust-lang/crates.io-index", d)
        else:
            require(d["req"] == "^0.1.0" and Path(d["path"]) == PACKAGES[expected].resolve(), d)


def shipping_features(*features):
    tree = subprocess.check_output(
        ["cargo", "tree", "--locked", "--workspace", "--target", "all",
         "-e", "normal,build", "--no-dedupe", "--prefix", "none", "-f", "{p}|{f}", *features],
        text=True)
    rows = [line.rsplit("|", 1)[1].split(",") for line in tree.splitlines()
            if line.startswith(PUBLISH + " v")]
    require(rows, "missing snapshot package")
    require(all("test-hooks" not in row for row in rows), "test-hooks in shipping graph")
    for line in tree.splitlines():
        if line.startswith(CLOCK + " v"):
            require("test-support" not in line.rsplit("|", 1)[1].split(","), "test-support in shipping graph")


def workspace():
    shipping_features()
    shipping_features("--features", PUBLISH + "/arc")
    root = tomllib.loads(Path("Cargo.toml").read_text())
    require(set(root) == {"workspace"} and root["workspace"]["resolver"] == "3", root.keys())
    require(sorted(root["workspace"]["members"]) == sorted(p.as_posix() for p in PACKAGES.values()),
            "explicit membership")
    manifests = {p for p in Path(".").rglob("Cargo.toml") if p.parts[0] not in ("target", ".git")}
    require(manifests == {Path("Cargo.toml"), *(p / "Cargo.toml" for p in PACKAGES.values())}, manifests)
    graph = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--locked", "--all-features", "--format-version", "1"]))
    dependency_graph.generate(graph, check=True)
    members = {p["name"]: p for p in graph["packages"] if p["id"] in graph["workspace_members"]}
    require(members.keys() == PACKAGES.keys(), members.keys())
    nodes = {n["id"]: n for n in graph["resolve"]["nodes"]}
    reviewed = {"libm", "stats_alloc", "rustfft", "num-complex", "num-integer", "num-traits",
                "autocfg", "strength_reduce", "transpose", "primal-check"}
    require(sorted(p["name"] for p in graph["packages"] if p["name"] not in members)
            == sorted(reviewed), "review transitive dependency changes")
    for p in graph["packages"]:
        name = p["name"]
        if name not in members:
            require(p["source"] == "registry+https://github.com/rust-lang/crates.io-index"
                    and p["license"] in ("MIT", "Apache-2.0 OR MIT", "MIT OR Apache-2.0"), name)
            if name == "libm":
                require(p["version"] == "0.2.16" and
                        sorted(nodes[p["id"]]["features"]) == ["arch", "default"], "libm resolution")
            continue
        directory = PACKAGES[name]
        require(Path(p["manifest_path"]) == (directory / "Cargo.toml").resolve(), name)
        require(p["edition"] == "2024" and p["rust_version"] == "1.90"
                and p["version"] == "0.1.0" and p["license"] == "MIT OR Apache-2.0"
                and p["features"] == {PUBLISH: {"arc": [], "test-hooks": []},
                                      CLOCK: {"test-support": []}}.get(name, {}), name)
        require(not (directory / "build.rs").exists() and all(
            t["kind"][0] in ("lib", "test", "bench", "example") for t in p["targets"]), name)
        edges(p)
        actual = {d["name"] for d in nodes[p["id"]]["deps"]
                  if any(k["kind"] != "dev" for k in d["dep_kinds"])}
        expected = set() if name in STANDALONE else {"libm" if name == PORTABLE else "transit_math_portable"}
        if name in (AIFF, FLAC):
            expected = {PCM.replace('-', '_')}
        require(actual == expected, actual)
        # A family groups packages without introducing a new decision scope.
        domain = Path(*directory.parts[:2])
        for folder in (directory, domain):
            for doc in ("AGENTS.md", "README.md", "docs/adr/README.md"):
                require((folder / doc).is_file(), folder / doc)
        credits.check(name, directory)
        for notice in NOTICES:
            require((directory / notice).read_bytes() == Path(notice).read_bytes(), notice)
        lib = (directory / "src/lib.rs").read_text(encoding="utf8")
        if name == FFT:
            for key, value in (("MIN_LEN", 256), ("MAX_LEN", 524288)):
                require(f"pub const {key}: usize = {value:_};" in lib, key)
        for attr in ("#![no_std]", "#![forbid(unsafe_code)]"):
            require(attr in lib.splitlines(), directory)
        for path in directory.rglob("*.rs"):
            code = path.read_text(encoding="utf8")
            require(len(code.splitlines()) <= 1500, path)
            if path.is_relative_to(directory / "src"):
                rust(code, name, path.name)


def check_pins(code, filename, count):
    # Hash the original ordered tuples, independent of imports and line endings.
    pins = re.findall(rb'\("[^"]+", 0x[0-9a-f_]+\)', code)
    actual = hashlib.sha256(b"\n".join(pins)).hexdigest()
    require(len(pins) == count and actual == SOURCE["pin_sha256"]["tests/" + filename], filename)


def reader_fixtures():
    record = json.loads(Path("docs/migrations/resample.json").read_text())
    directory = PACKAGES[READER]
    # Preserve the captured table fingerprint and ordered position, rate, output triples.
    code = (directory / "tests/pins.rs").read_bytes()
    require(record["table_fnv1a"].encode() in code.replace(b"_", b""), "reader table")
    vectors = re.findall(rb"\(\s*([-0-9.]+),\s*([0-9.]+),\s*(0x[0-9a-f_]+)\)", code)
    actual = hashlib.sha256(b"\n".join(b" ".join(v) for v in vectors)).hexdigest()
    require(len(vectors) == 8 and actual == record["outputs_sha256"], "reader outputs")


def fixtures():
    reader_fixtures()
    require(digest(PACKAGES["transit-audio-pan"] / "tests/exact.txt") ==
            "dffb4db6e2cb34ae9b5b7bf7fb4b9ed0a845f2c6525a4d58c5510bf1f3edccc5",
            "pan exact-center table SHA-256")
    for package, filename, count in ((PORTABLE, "tables.rs", 35), (FFT, "fft_pinned.rs", 98)):
        check_pins((PACKAGES[package] / "tests" / filename).read_bytes(), filename, count)
    hashes = SOURCE["sha256"]
    remaining = {name for name in hashes if name.startswith("tests/data/") and name.endswith(".txt")}
    for package in (PORTABLE, FFT, GAIN):
        folder = PACKAGES[package]
        data = folder / "tests/data"
        generator, = data.glob("*.py")
        with tempfile.TemporaryDirectory() as temp:
            subprocess.run([sys.executable, "-I", str(generator), temp], check=True)
            generated = {p.name for p in Path(temp).iterdir()}
            require(generated == {p.name for p in data.glob("*.txt")}, data)
            for name in sorted(generated):
                path = Path(temp) / name
                key = "tests/data/" + name
                actual = digest(path)
                require(key in remaining and actual == hashes[key]
                        and path.read_bytes() == (data / name).read_bytes(), name)
                remaining.remove(key)
                print(name, actual)
    require(not remaining, f"missing reference sets: {sorted(remaining)}")


def markdown_encoding(path, text):
    # A UTF-8 C2 xx sequence decoded as Latin-1 leaves a spurious U+00C2.
    bad = re.search(r"\u00c2[\u0080-\u00bf]", text)
    if bad:
        line = text.count("\n", 0, bad.start()) + 1
        raise ValueError(f"{path}:{line}: suspected double-encoded UTF-8")


def reject_hooks(*args):
    try:
        shipping_features(*args)
    except ValueError as error:
        if str(error) != "test-hooks in shipping graph":
            raise
    else:
        raise ValueError("accepted test-hooks in shipping graph")


def negative_cases():
    try:
        shipping_features("--features", CLOCK + "/test-support")
    except ValueError as error:
        if str(error) != "test-support in shipping graph":
            raise
    else:
        raise ValueError("accepted test-support in shipping graph")
    reject_hooks("--features", PUBLISH + "/arc," + PUBLISH + "/test-hooks")
    # Exercise feature forwarding through a real consumer dependency.
    with tempfile.TemporaryDirectory() as temp:
        manifest = Path(temp) / "Cargo.toml"
        manifest.with_name("lib.rs").touch()
        manifest.write_text(f"""[workspace]
[package]
name = "snapshot-consumer"
version = "0.0.0"
edition = "2024"
[lib]
path = "lib.rs"
[dependencies]
{PUBLISH} = {{ path = {json.dumps(PACKAGES[PUBLISH].resolve().as_posix(), ensure_ascii=False)} }}
[features]
collisions = ["{PUBLISH}/test-hooks"]
""", encoding="utf8")
        args = ["--manifest-path", str(manifest)]
        subprocess.run(["cargo", "generate-lockfile", "--offline", *args], check=True)
        shipping_features(*args)
        reject_hooks(*args, "--features", "collisions")

    markdown_encoding("valid.md", "\u00c2ge \u00b7 JSON")
    try:
        markdown_encoding("nested/bad.md", "graph\n\u00c2\u00b7 JSON")
    except ValueError:
        pass
    else:
        raise ValueError("accepted a double-encoded Markdown separator")

    with tempfile.TemporaryDirectory() as temp:
        folder = Path(temp)
        for file in credits.PROJECT | {"README.md": None}:
            (folder / file).write_bytes((PACKAGES[READER] / file).read_bytes())
        credits.check(READER, folder)
        for file in ("NOTICE", "LICENSE-MIT", "README.md"):
            bad = folder / file
            original = bad.read_bytes()
            if file == "NOTICE":
                bad.unlink()
            else:
                bad.write_bytes(b"unreviewed")
            try:
                credits.check(READER, folder)
            except ValueError:
                bad.write_bytes(original)
            else:
                raise ValueError(f"accepted missing or altered {file}")

    for code in ("x.sin()", "f64 :: exp(x)", "use libm as backend;", "rustfft::FftPlanner",
                 'include!(concat!(env!("OUT_DIR"), "/table.rs"));', "x.mul_add(a, b)",
                 "m64::mul_add(x,a,b)", "x.algebraic_add(y)", "extern crate alloc;"):
        try:
            rust(code, FFT, "lib.rs")
        except ValueError:
            continue
        raise ValueError(f"accepted {code}")
    dep = dict(name="libm", req="=0.2.16", source="registry+https://github.com/rust-lang/crates.io-index",
               kind=None, uses_default_features=True)
    for name in STANDALONE | {AIFF, FLAC}:
        try:
            edges(dict(name=name, dependencies=[dep]))
        except ValueError:
            continue
        raise ValueError(f"accepted a dependency for {name}")
    for change in (dict(kind="build"), dict(optional=True), dict(name="rustfft"),
                   dict(req="^0.2.16"), dict(uses_default_features=False), dict(features=["unstable"])):
        try:
            edges(dict(name=PORTABLE, dependencies=[dep | change]))
        except ValueError:
            continue
        raise ValueError(f"accepted {change}")


if __name__ == "__main__":
    negative_cases()
    workspace()
    fixtures()
    for path in Path(".").rglob("*.md"):
        if path.parts[0] in ("target", ".git"):
            continue
        text = path.read_text(encoding="utf8")
        markdown_encoding(path, text)
        for link in re.findall(r"\]\(([^)]+)\)", text):
            if "://" not in link:
                require((path.parent / link.split("#")[0]).exists(), (path, link))
    print("Repository checks passed")
