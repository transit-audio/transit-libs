"""Build only the temporary study binary. No workspace or DAW changes."""
from hashlib import sha256
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
from tempfile import TemporaryDirectory

from oracle import validate


def run(production):
    here = Path(__file__).resolve().parent
    packages = (here.parents[1] / "Cargo.lock").read_text(encoding="utf8").split("[[package]]")
    stats, = [p.strip() for p in packages if p.strip().startswith('name = "stats_alloc"')]
    if 'version = "0.1.10"' not in stats:
        raise ValueError("Review the allocation counter before changing the study")
    with TemporaryDirectory(prefix="tempo-study-") as folder:
        tmp = Path(folder)
        (tmp / "src").mkdir()
        shutil.copyfile(here / "probe.rs", tmp / "src/main.rs")
        dependency = ""
        if production:
            shutil.copyfile(here / "production.rs", tmp / "src/production.rs")
            shutil.copyfile(here / "meter.rs", tmp / "src/meter.rs")
            path = json.dumps(str(here.parents[1] / "crates/time/musical"))
            dependency = "transit-time-musical = { path = " + path + " }"
        (tmp / "Cargo.toml").write_text("""[package]
name = "tempo-study"
version = "0.0.0"
edition = "2024"
publish = false
[dependencies]
stats_alloc = "=0.1.10"
""" + dependency + """
[features]
production = []
default = """ + ('["production"]' if production else '[]') + """
[profile.release]
overflow-checks = true
""", encoding="utf8")
        env = {k: v for k, v in os.environ.items()
               if not k.startswith(("CARGO_PROFILE_", "CARGO_TARGET_", "RUSTFLAGS",
                                    "CARGO_ENCODED_RUSTFLAGS", "RUSTC_WRAPPER"))}
        env["CARGO_TARGET_DIR"] = str(tmp / "target")

        def call(*cmd, **kwargs):
            subprocess.run(cmd, cwd=tmp, env=env, check=True, **kwargs)

        call("rustc", "-Vv")
        call("cargo", "generate-lockfile", "--offline")
        lock = (tmp / "Cargo.lock").read_text(encoding="utf8").split("[[package]]")[1:]
        assert stats in [p.strip() for p in lock] and len(lock) == 2 + int(production)
        call("cargo", "clippy", "--release", "--offline", "--locked", "--", "-D", "warnings")
        call("cargo", "build", "--release", "--offline", "--locked")
        exe = tmp / "target/release" / ("tempo-study.exe" if os.name == "nt" else "tempo-study")
        data = tmp / "results.txt"
        with data.open("wb") as stream:
            call(exe, "dump", stdout=stream)
        print("Row SHA-256", sha256(data.read_bytes()).hexdigest(), flush=True)
        call(exe)
        validate(data)


if __name__ == "__main__":
    if not __debug__ or sys.argv[1:] not in ([], ["--production"]):
        raise SystemExit("Run with assertions enabled and optional --production")
    run("--production" in sys.argv)
