"""Test actual Cargo archives and version-only consumers outside the checkout."""
import argparse

import credits
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import tarfile
import tempfile
import tomllib

ROOT = Path(__file__).resolve().parents[1]
PORTABLE = "transit-math-portable"


def cargo(directory, *args, output=False):
    env = {k: v for k, v in os.environ.items()
           if not k.startswith(("CARGO_", "RUSTFLAGS", "RUSTDOCFLAGS", "RUSTC"))}
    # Registry cache is needed only to prepare the directory source.
    if directory != ROOT:
        env["CARGO_HOME"] = str(directory.parent / "home")
        env["CARGO_TARGET_DIR"] = str(directory.parent / "build")
    return subprocess.run(["cargo", "--offline", *args], cwd=directory, env=env,
                          check=True, stdout=subprocess.PIPE if output else None).stdout


def verify(tmp, selected=None):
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
    for manifest in ROOT.glob("crates/*/*/Cargo.toml"):
        pkg = tomllib.loads(manifest.read_text())["package"]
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
        data = tomllib.loads((dest / "Cargo.toml").read_text())
        if any("path" in spec for spec in data["dependencies"].values()):
            raise ValueError(f"path dependency in {name}")
        (dest / ".cargo-checksum.json").write_text(json.dumps({
            "files": {f: hashlib.sha256((dest / f).read_bytes()).hexdigest() for f in expected},
            "package": hashlib.sha256(archive.read_bytes()).hexdigest(),
        }))
        packages[name] = (version, dest)

    if selected and not set(selected) <= packages.keys():
        raise ValueError(f"unknown packages: {set(selected) - packages.keys()}")
    for name, (version, dest) in packages.items():
        if selected and name not in selected:
            continue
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
            f'[dependencies]\n{name} = "={version}"\n')
        example = (dest / "README.md").read_text(encoding="utf8").split("~~~rust")[1].split("~~~")[0]
        (app / "src/main.rs").write_text("fn main() {\n" + example + "}\n")
        graph = json.loads(cargo(app, "metadata", "--format-version", "1", output=True))
        resolved = {p["name"]: p for p in graph["packages"] if p["id"] != graph["resolve"]["root"]}
        if set(resolved) != {name, PORTABLE, "libm"} or any(
                not p["source"] or not p["source"].startswith("registry+") for p in resolved.values()):
            raise ValueError(f"unexpected dependencies for {name}")
        backend = resolved["libm"]
        node = next(n for n in graph["resolve"]["nodes"] if n["id"] == backend["id"])
        if backend["version"] != "0.2.16" or sorted(node["features"]) != ["arch", "default"]:
            raise ValueError(node)
        cargo(app, "tree", "--locked", "-e", "normal,features")
        cargo(app, "run", "--locked")
        cargo(app, "run", "--locked", "--release")
        tests = app / "tests"
        tests.mkdir()
        if name == "transit-audio-resample":
            shutil.copy(dest / "tests/pins.rs", tests)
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
""")
        else:
            pins = "tables.rs" if name == PORTABLE else "fft_pinned.rs"
            shutil.copy(dest / "tests" / pins, tests)
            shutil.copytree(dest / "tests/common", tests / "common")
            if name != PORTABLE:
                shutil.copytree(dest / "tests/fft_support", tests / "fft_support")
        cargo(app, "test", "--locked")
        cargo(app, "test", "--locked", "--release")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    group = parser.add_mutually_exclusive_group()
    group.add_argument("--workspace", action="store_true", help="test all packages (default)")
    group.add_argument("-p", "--package", action="append", help="test just this package, repeatable")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as directory:
        tmp = Path(directory).resolve()
        if tmp.is_relative_to(ROOT):
            raise ValueError("set TMPDIR outside the repository")
        verify(tmp, args.package)
