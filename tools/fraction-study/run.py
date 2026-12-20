"""Build a temporary, checked variant of the production prefix algorithm."""
from hashlib import sha256
import json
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


def adapt():
    src = (CRATE / "src/lib.rs").read_text(encoding="utf8")
    core = (src[src.index("const LIMIT:"):src.index("#[derive(Debug, PartialEq)]\nstruct Row")]
            + src[src.index("fn reserved"):src.index("impl PreparedMap")]
            + "impl Map {\n" + src[src.index("    pub fn prepare"):src.index("            let due = project")])
    # Keep these changes explicit and fail on source drift.
    edits = [
        ("const MAX: usize = 10_001;", ""),
        ("end: i64, count: usize)", "end: i64, count: usize, stop: &mut impl FnMut()->bool)"),
        ("for i in self.through..rows.len() {", """for i in self.through..rows.len() {
            if stop() {return Err(Error::Storage)}"""),
        ("pub fn prepare(hz: u32, events: &[Change]) -> Result<Self, Error> {", """
        fn prepare(hz:u32,events:&[Change])->Res<Self>{
            Self::until(hz,events,||false)
        }
        fn until(hz:u32,events:&[Change],mut stop:impl FnMut()->bool)->Res<Self>{"""),
        ("for ev in events {", "for ev in events {if stop(){return Err(Error::Storage)}"),
        ("through: usize,", "through: usize, work: usize,"),
        ("for (x, y) in &mut self.limbs {", """self.work += self.limbs.len();
            if self.work > WORK {return Err(Error::Storage)}
            for (x, y) in &mut self.limbs {"""),
        ("exact.advance(&rows, t, events.len())?;", """exact.advance(&rows, t, events.len(), &mut stop)?;
                exact.work += exact.limbs.len();
                if exact.work > WORK {return Err(Error::Storage)}"""),
        ("below 10,001", "below 98,304"),
        ("1 << 58", "1 << 56"),
        ("whole > LIMIT as u128 || (whole == LIMIT as u128", "whole > F as u128 || (whole == F as u128"),
        ("whole * m + ", ""),
    ]
    for before, after in edits:
        assert core.count(before) == 1, before
        core = core.replace(before, after)
    # Store the small signed phase relative to the first eligible grid unit.
    core += """
            // The omitted residual can carry across a grid boundary.
            let step = -(-code).div_euclid(4*i128::from(q));
            if whole as i128+step > F {return Err(Error::Range)}
            let phase = code - step * 4 * i128::from(q);
            rows.push(Row {p:p as i128, q:q as i64, tick:t, due:whole as i128+step, phase});
        }
        Ok(Self{rows,work:exact.work})
    }
}
"""
    return (HERE / "kernel.rs").read_text(encoding="utf8").replace("// SHARED", core)


def run():
    with TemporaryDirectory(prefix="fraction-study-") as folder:
        tmp = Path(folder)
        (tmp / "src").mkdir()
        (tmp / "src/main.rs").write_text(adapt(), encoding="utf8")
        shutil.copyfile(HERE / "proof.rs", tmp / "src/proof.rs")
        (tmp / "Cargo.toml").write_text("""[package]
name = "fraction-study"
version = "0.0.0"
edition = "2024"
publish = false
[dependencies]
stats_alloc = "=0.1.10"
transit-time-musical = {path = """ + json.dumps(str(CRATE)) + """}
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
        assert len(lock) == 3 and stats.strip() in (ROOT / "Cargo.lock").read_text(encoding="utf8")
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
        assert digest == "3b5b4663cf1eb837322f4fec0982cff5631aac0bff02764304c93f34b523f950"


if __name__ == "__main__":
    if not __debug__ or len(sys.argv) != 1:
        raise SystemExit("Run with assertions and no arguments")
    run()
