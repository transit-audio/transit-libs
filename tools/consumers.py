"""Test actual Cargo archives and version-only consumers outside the checkout."""
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import tarfile
import tempfile
import tomllib

import credits

ROOT = Path(__file__).resolve().parents[1]
PORTABLE = "transit-math-portable"
FLAC = "transit-audio-file-flac"
AIFF = "transit-audio-file-aiff"
STANDALONE = {
    "transit-realtime-publish",
    "transit-audio-delay",
    "transit-audio-file-wav",
    "transit-time-device-clock",
    "transit-audio-biquad", "transit-audio-pcm", "transit-audio-peak",
    "transit-audio-smoothing", "transit-time-rate-map", "transit-midi-clock", "transit-midi-file", "transit-midi-notes", "transit-time-timecode", "transit-time-musical",
}


def cargo(directory, *args, output=False):
    env = {k: v for k, v in os.environ.items()
           if not k.startswith(("CARGO_", "RUSTFLAGS", "RUSTDOCFLAGS", "RUSTC"))}
    # Registry cache is needed only to prepare the directory source.
    if directory != ROOT:
        env["CARGO_HOME"] = str(directory.parent / "home")
        env["CARGO_TARGET_DIR"] = str(directory.parent / "build")
    return subprocess.run(["cargo", "--offline", *args], cwd=directory, env=env,
                          check=True, stdout=subprocess.PIPE if output else None).stdout


def verify(tmp):
    vendor = tmp / "vendor"
    cargo(ROOT, "vendor", "--locked", str(vendor), output=True)
    cargo(ROOT, "package", "--workspace", "--no-verify", "--allow-dirty",
          "--exclude-lockfile", "--locked")
    config = tmp / ".cargo"
    config.mkdir()
    (config / "config.toml").write_text(
        '[source.crates-io]\nreplace-with = "archives"\n[source.archives]\n'
        f'directory = {json.dumps(vendor.as_posix())}\n', encoding="utf8")
    packages = {}
    members = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf8"))["workspace"]["members"]
    for member in members:
        manifest = ROOT / member / "Cargo.toml"
        pkg = tomllib.loads(manifest.read_text(encoding="utf8"))["package"]
        name, version = pkg["name"], pkg["version"]
        base = f"{name}-{version}"
        archive = ROOT / "target/package" / (base + ".crate")
        dest = vendor / base
        with tarfile.open(archive) as tar:
            files = {p.relative_to(manifest.parent).as_posix()
                     for p in manifest.parent.rglob("*") if p.is_file()}
            expected = files | {"Cargo.toml.orig", ".cargo_vcs_info.json"}
            if sorted(tar.getnames()) != sorted(f"{base}/{f}" for f in expected):
                raise ValueError(f"unexpected archive contents for {name}: {tar.getnames()}")
            tar.extractall(vendor, filter="data")
        credits.check(name, dest)
        for f in files:
            if (dest / ("Cargo.toml.orig" if f == "Cargo.toml" else f)).read_bytes() != (manifest.parent / f).read_bytes():
                raise ValueError(f"archive differs: {name}/{f}")
        data = tomllib.loads((dest / "Cargo.toml").read_text(encoding="utf8"))
        if any("path" in spec for spec in data.get("dependencies", {}).values()):
            raise ValueError(f"path dependency in {name}")
        (dest / ".cargo-checksum.json").write_text(json.dumps({
            "files": {f: hashlib.sha256((dest / f).read_bytes()).hexdigest() for f in expected},
            "package": hashlib.sha256(archive.read_bytes()).hexdigest(),
        }))
        packages[name] = (version, dest)

    for name, (version, dest) in packages.items():
        # Keep generated lockfiles out of the immutable directory source.
        test = tmp / (name + "-tests")
        with tarfile.open(ROOT / "target/package" / (dest.name + ".crate")) as tar:
            tar.extractall(tmp, filter="data")
        (tmp / dest.name).rename(test)
        cargo(test, "test")
        app = tmp / name
        (app / "src").mkdir(parents=True)
        (app / "Cargo.toml").write_text(
            f'[package]\nname = "use-{name}"\nversion = "0.0.0"\nedition = "2024"\n'
            f'[dependencies]\n{name} = "={version}"\n', encoding="utf8")
        example = (dest / "README.md").read_text(encoding="utf8").split("~~~rust")[1].split("~~~")[0]
        (app / "src/main.rs").write_text("fn main() {\n" + example + "}\n", encoding="utf8")
        graph = json.loads(cargo(app, "metadata", "--format-version", "1", output=True))
        resolved = {p["name"]: p for p in graph["packages"] if p["id"] != graph["resolve"]["root"]}
        expected = {name} if name in STANDALONE else {name, PORTABLE, "libm"}
        if name in (AIFF, FLAC):
            expected = {name, "transit-audio-pcm"}
        if set(resolved) != expected or any(
                not p["source"] or not p["source"].startswith("registry+") for p in resolved.values()):
            raise ValueError(f"unexpected dependencies for {name}")
        if name not in STANDALONE and name not in (AIFF, FLAC):
            backend = resolved["libm"]
            node = next(n for n in graph["resolve"]["nodes"] if n["id"] == backend["id"])
            if backend["version"] != "0.2.16" or sorted(node["features"]) != ["arch", "default"]:
                raise ValueError(node)
        cargo(app, "tree", "--locked", "-e", "normal,features")
        cargo(app, "run", "--locked")
        cargo(app, "run", "--locked", "--release")
        tests = app / "tests"
        tests.mkdir()
        if name in STANDALONE or name in (AIFF, FLAC, "transit-audio-pan", "transit-audio-resample", "transit-audio-loudness"):
            shutil.copy(dest / "tests/pins.rs", tests)
            if name == "transit-audio-pan":
                shutil.copy(dest / "tests/exact.txt", tests)
            if name == "transit-realtime-publish":
                with (app / "Cargo.toml").open("a", encoding="utf8") as manifest:
                    manifest.write(f'[features]\ntest-hooks = ["{name}/test-hooks"]\n')
                shutil.copy(dest / "tests/hooks.rs", tests)
                cargo(app, "test", "--locked", "--features", "test-hooks", "--test", "hooks")
                cargo(app, "build", "--locked", "--release", "--features", f"{name}/arc")
            if name == "transit-time-musical":
                shutil.copy(dest / "tests/meter.rs", tests)
                shutil.copy(dest / "tests/grid.rs", tests)
            if name == "transit-midi-clock":
                shutil.copy(dest / "tests/messages.rs", tests)
                adapter = tests / "adapter.rs"
                shutil.copy(dest / "examples/adapter.rs", adapter)
                cargo(app, "test", "--locked", "--features", f"{name}/test-support", "--test", "adapter")
                adapter.unlink()
            if name == "transit-midi-file":
                shutil.copy(dest / "tests/boundary.rs", tests)
            if name == "transit-audio-delay":
                shutil.copy(dest / "tests/sample_benchmark.rs", tests)
                shutil.copy(dest / "tests/moving_benchmark.rs", tests)
                shutil.copy(dest / "tests/block_pins.rs", tests)
            if name in (AIFF, "transit-midi-file", "transit-audio-file-wav", "transit-audio-delay"):
                shutil.copytree(dest / "tests/oracle", tests / "oracle")
            if name == FLAC:
                shutil.copy(dest / "tests/adapter.rs", tests)
                shutil.copytree(dest / "tests/adapter", tests / "adapter")
                shutil.copy(dest / "tests/writer.rs", tests)
                shutil.copytree(dest / "tests/pins", tests / "pins")
            if name == AIFF:
                shutil.copy(dest / "tests/report.rs", tests)
                shutil.copy(dest / "tests/revision.rs", tests)
            if name in (AIFF, FLAC):
                shutil.copy(dest / "tests/recovery.rs", tests)
                shutil.copy(dest / "tests/model.rs", tests)
            if name in (AIFF, "transit-audio-file-wav"):
                shutil.copy(dest / "tests/failure.rs", tests)
                shutil.copy(dest / "tests/editor.rs", tests)
            if name == "transit-audio-file-wav":
                shutil.copy(dest / "tests/output.rs", tests)
                shutil.copy(dest / "tests/recovery.rs", tests)
                shutil.copy(dest / "tests/limits.rs", tests)
            if name == "transit-audio-pcm":
                shutil.copy(dest / "tests/decode.rs", tests)
                shutil.copy(dest / "tests/boundary.rs", tests)
                shutil.copy(dest / "tests/codes.rs", tests)
            if name == "transit-audio-loudness":
                shutil.copy(dest / "tests/reset_weights.rs", tests)
                for suite in ("measurement", "measurement_words", "live", "peak"):
                    shutil.copy(dest / f"tests/{suite}.rs", tests)
        elif name == "transit-audio-gain":
            # The full gain suite also needs portable for its negative control.
            # Exercise the captured decade pins without adding that dependency.
            (tests / "pins.rs").write_text("""
#[test]
fn decades() {
    for (db, bits) in [(-140., 0x33d6_bf95), (-60., 0x3a83_126f), (0., 0x3f80_0000)] {
        assert_eq!(transit_audio_gain::db_to_gain(db).to_bits(), bits);
    }
}
""", encoding="utf8")
        else:
            pins = "tables.rs" if name == PORTABLE else "fft_pinned.rs"
            shutil.copy(dest / "tests" / pins, tests)
            shutil.copytree(dest / "tests/common", tests / "common")
            if name != PORTABLE:
                shutil.copytree(dest / "tests/fft_support", tests / "fft_support")
        cargo(app, "test", "--locked")
        cargo(app, "test", "--locked", "--release")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as directory:
        tmp = Path(directory).resolve()
        if tmp.is_relative_to(ROOT):
            raise ValueError("set TMPDIR outside the repository")
        verify(tmp)
