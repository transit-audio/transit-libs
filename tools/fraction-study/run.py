"""Attach private-state checks to a temporary copy of the production crate."""
from hashlib import sha256
import os
from pathlib import Path
import shutil
import subprocess
import sys
from tempfile import TemporaryDirectory

from oracle import verify, write_pairs

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
CRATE = ROOT / "crates/time/musical"


def run():
    with TemporaryDirectory(prefix="fraction-study-") as folder:
        tmp = Path(folder)
        shutil.copytree(CRATE / "src", tmp / "src")
        shutil.copyfile(HERE / "proof.rs", tmp / "src/proof.rs")
        with (tmp / "src/lib.rs").open("a", encoding="utf8") as lib:
            lib.write("\npub use fractional::proof::run;\n")
        with (tmp / "src/fractional.rs").open("a", encoding="utf8") as module:
            module.write('\npub mod proof { include!("proof.rs"); }\n')
        (tmp / "src/main.rs").write_text("fn main() { fraction_study::run() }", encoding="utf8")
        (tmp / "Cargo.toml").write_text("""[package]
name = "fraction-study"
version = "0.0.0"
edition = "2024"
publish = false
[dependencies]
stats_alloc = "=0.1.10"
[profile.release]
overflow-checks = true
""", encoding="utf8")
        env = {k: v for k, v in os.environ.items() if not k.startswith(
            ("CARGO_PROFILE_", "CARGO_TARGET_", "RUSTFLAGS", "CARGO_ENCODED_RUSTFLAGS", "RUSTC_WRAPPER"))}
        env["CARGO_TARGET_DIR"] = str(tmp / "target")

        def call(*cmd, **kw):
            subprocess.run(cmd, cwd=tmp, env=env, check=True, **kw)

        call("rustc", "-Vv")
        call("cargo", "generate-lockfile", "--offline")
        lock = (tmp / "Cargo.lock").read_text(encoding="utf8").split("[[package]]")[1:]
        stats, = [p for p in lock if 'name = "stats_alloc"' in p]
        assert len(lock) == 2 and stats.strip() in (ROOT / "Cargo.lock").read_text(encoding="utf8")
        call("cargo", "clippy", "--release", "--locked", "--offline", "--", "-D", "warnings")
        call("cargo", "build", "--release", "--locked", "--offline")
        exe = tmp / "target/release" / ("fraction-study.exe" if os.name == "nt" else "fraction-study")
        data = tmp / "results"
        write_pairs(tmp)
        with data.open("wb") as stream:
            call(exe, stdout=stream)
        verify(data)
        digest = sha256(data.read_bytes()).hexdigest()
        print("Determinism SHA-256", digest, flush=True)
        assert digest == "c5cc699933ba53d5584711a03bb28ba87c4bfaec8616ed0a00b779d708145a46"


if __name__ == "__main__":
    if not __debug__ or len(sys.argv) != 1:
        raise SystemExit("Run with assertions and no arguments")
    run()
