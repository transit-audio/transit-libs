"""Each single-fault variant must compile and fail a schedule assertion."""
from pathlib import Path
import subprocess
import tempfile

BASE = Path(__file__).resolve().parents[2] / "crates/realtime/publish"
SOURCE = (BASE / "src/protocol.rs").read_text(encoding="utf8")
RELOAD = "self.sequence.load(SeqCst) == first"
ODD = "slot.sequence.store(next - 1, SeqCst);"
MUTATIONS = {
    "no validation": (RELOAD, "true"),
    "unvalidated empty": (RELOAD, "matches!(value, Read::Empty(_)) || " + RELOAD),
    "late busy": (ODD, "if let Some(data) = words { slot.words[0].store(data[0], SeqCst); } " + ODD),
    "sequence wrap": (".checked_add(2).ok_or(Exhausted)?", ".wrapping_add(2)"),
    "two writers": ("slot.claimed.compare_exchange(0, 1, SeqCst, SeqCst).ok()?;", ""),
    "stale result": ("self.control.load(SeqCst) == first", "true"),
    "producer reuse": ("slot.producer.compare_exchange(0, 1, SeqCst, SeqCst).ok()?;", ""),
    "overwrite winner": ("slot.control.load(SeqCst) != base | PENDING", "false"),
}
EXPECTED = {
    "no validation": "snapshot_interleavings",
    "unvalidated empty": "snapshot_interleavings",
    "late busy": "consecutive_payloads",
    "sequence wrap": "exhaustion_at_last_three_publications",
    "two writers": "claim_race_and_release",
    "stale result": "terminal_interleavings",
    "producer reuse": "unique_terminal_roles",
    "overwrite winner": "terminal_interleavings",
}


def main():
    with tempfile.TemporaryDirectory() as directory:
        root = Path(directory)
        (root / "src").mkdir()
        (root / "tests").mkdir()
        tests = root / "tests/schedules.rs"
        tests.write_bytes((BASE / "tests/schedules.rs").read_bytes())
        for name, change in [("original", None), *MUTATIONS.items()]:
            source = SOURCE
            if change:
                old, new = change
                if source.count(old) != 1:
                    raise ValueError(f"mutation anchor changed: {name}")
                source = source.replace(old, new)
                if name == "sequence wrap":
                    source = source.replace("next - 1", "next.wrapping_sub(1)")
                if name == "late busy":
                    source = source.replace("slot.words.iter().zip(values) {",
                                            "slot.words.iter().zip(values).skip(1) {")
            (root / "src/protocol.rs").write_text(source, encoding="utf8")
            subprocess.run(["rustc", "--edition=2024", "--test", str(tests), "-o",
                            str(root / "model.exe")], check=True)
            run = subprocess.run([str(root / "model.exe")], capture_output=True, text=True)
            if (change and (run.returncode != 101 or
                            f"test {EXPECTED[name]} ... FAILED" not in run.stdout or
                            "overflow" in run.stdout or "actor " not in run.stdout and
                            "assertion" not in run.stdout)
                    or not change and run.returncode):
                raise RuntimeError((name, run.stdout, run.stderr))
            print(name, "detected" if change else "passed")


if __name__ == "__main__":
    main()
