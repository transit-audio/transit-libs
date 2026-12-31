"""Run named negative controls in temporary copies of the three clock packages."""
from pathlib import Path
import shutil
import subprocess
from tempfile import TemporaryDirectory

ROOT = Path(__file__).resolve().parents[2] / "crates"
# Each change has exactly one anchor and must fail the designated assertion.
CASES = {
    ("midi/clock", "pins"): [
        ("lib", "self.data.events.span_cancelled = self.pending.is_some()", "self.data.events.span_cancelled = false", "span_gate_precedes_count_eviction"),
        ("lib", "((u128::from(t.growth) * threshold) >> 32)", "0", "strict_growth_inclusive_consistency"),
        ("lib", "65536 * u128::from(a.abs_diff(b))", "0", "strict_growth_inclusive_consistency"),
        ("lib", "self.data.events.rollback = true;", "self.last = Some(Point { i, ns }); self.data.events.rollback = true;", "rollback_watermark_and_failed_interval"),
        ("lib", "self.data.events.short = true;\n                self.guard(point);", "self.data.events.short = true;", "rollback_watermark_and_failed_interval"),
        ("lib", "i128::from(p.ns - origin.ns)", "(p.ns as f64 - origin.ns as f64) as i128", "admission_and_exact_deadline"),
        ("view", " > 24 * period.p", " >= 24 * period.p", "admission_and_exact_deadline"),
        ("view", "24 * period.p", "24 * (period.p/u128::from(period.q))*u128::from(period.q)", "fractional_timeout_and_ordinal_fit"),
        ("view", "self.points.saturating_sub(1)", "self.points", "fractional_timeout_and_ordinal_fit"),
        ("lib", "(n * xy - x * y) as u128", "u128::from(points.last().unwrap().ns-origin.ns)*(n*xx-x*x) as u128/u128::from(points.last().unwrap().i-origin.i)", "fractional_timeout_and_ordinal_fit"),
        ("lib", "*self = Self::new(generation, self.settings);", "self.data.serial=None;", "gap_rollback_and_reset"),
        ("lib", "ns < prev.ns", "ns <= prev.ns", "quarantine_needs_one_unbroken_beat"),
        ("lib", "self.data.clean < 24", "self.data.clean < 23", "quarantine_needs_one_unbroken_beat"),
    ],
    ("midi/clock", "messages"): [
        ("source", "self.pending_unplaced = self.pending.is_some();", "self.pending_unplaced = self.pending.is_some(); self.discontinuity=true;", "pulse_mark_does_not_leak_to_a_later_intent"),
        ("source", "let receipt = self.clock_receipt?;", "let receipt = self.cadence().last_arrival()?.min(now);", "expiry_uses_clock_receipts_even_when_stamps_regress"),
        ("source", "self.consumed = true;", "self.consumed=true; self.pending=None;", "pending_survives_expiry"),
        ("source", "let a = self.active.as_mut()?;", "self.active = None; let a = self.active.as_mut()?;", "ordered_expiry"),
        ("source", ".map(|w| w + 1)", ".map(|_| serial)", "intent_boundary_orders"),
        ("source", "p.kind == Kind::Start", "p.kind == Kind::Continue", "intent_boundary_orders"),
        ("source", "self.paired = !self.cadence().events().rollback", "self.paired=true", "unplaced_and_rollback"),
        ("source", "position,\n                            ordinal,", "position,ordinal:0,", "intent_boundary_orders"),
    ],
    ("time/rate-map", "pins"): [
        ("events", "i.filtered = old.active;", "i.filtered = p.active;", "activation_frame_owns_the_approach"),
        ("history", "&& a.position.address.provenance() == b.position.address.provenance()", "", "exact_sample_at_grid_join_retains_its_number"),
        ("lib", "if cut.frame < f || cut.frame >= end", "if cut.frame < f", "malformed_headers_and_group_charges"),
        ("lib", "p.lap = 0;", "p.lap = 1;", "approach_bound_and_cycle_revision"),
        ("lib", "before.rate = v;", "before.rate = v; before.bound = None;", "approach_bound_and_cycle_revision"),
        ("events", "delta + segment.step - 1", "delta", "charge_pieces_and_retry_every_prefix"),
        ("events", "include_upper: false", "include_upper: true", "charge_pieces_and_retry_every_prefix"),
        ("events", "filtered: p.active,", "filtered: true,", "approach_bound_and_cycle_revision"),
        ("events", "lo += 1;", "charges.probes -= 1; lo += 1;", "charge_pieces_and_retry_every_prefix"),
        ("history", "if s.end > committed_end", "if false", "history_requires_committed_end"),
        ("history", "epoch != self.epoch || system != self.system", "system != self.system", "history_requires_committed_end"),
        ("history", "self.head = self.slot(1);", "", "each_history_boundary_survives_ring_rotation"),
        ("history", "self.slots[self.slot(mid)]", "self.slots[mid]", "rotated_search_respects_stopped_intervals"),
        ("history", "&& a.advance == b.advance", "", "each_history_boundary_survives_ring_rotation"),
        ("history", "a.context == b.context", "a.context.run == b.context.run", "each_history_boundary_survives_ring_rotation"),
        ("history", "a.context == b.context", "a.context.revision == b.context.revision", "each_history_boundary_survives_ring_rotation"),
        ("history", "a.position.phase == b.position.phase", "a.position.phase as f64 == b.position.phase as f64", "a_single_code_discontinuity_does_not_coalesce"),
        ("history", "self.slots[slot].extends(entry)", "false", "partition_and_history"),
        ("history", "&& a.part == b.part", "", "full_ring_keeps_lap_and_part_boundaries"),
        ("history", "first <= frame", "first < frame", "full_ring_keeps_lap_and_part_boundaries"),
        ("history", "epoch != self.epoch || system != self.system", "epoch != self.epoch", "partition_and_history"),
        ("history", "if epoch != self.epoch {", "if false {", "partition_and_history"),
        ("history", "return Ok(Lookup::Gone);", "return Ok(Lookup::NotYet);", "full_ring_keeps_lap_and_part_boundaries"),
        ("events", "o.frame < unserved", "o.frame <= unserved", "wrap_both_pieces_or_neither"),
        ("events", "include_lower: true", "include_lower: false", "fresh_sample_hold_and_cut"),
    ],
    ("time/musical", "grid"): [
        ("lib", "let code = if uncertain {", "let code = if false {", "complementary_remainders_restore_exact_boundary"),
        ("fractional", "r.due <= x", "r.due < x", "exact_join_selects_new_row"),
        ("lib", "v.base + i128::from(v.rem != 0)", "v.base", "adjacent_codes_survive_view_rounding"),
        ("lib", "let v = self.at(code)?;", "let v = self.at((code as f64) as i128)?;", "adjacent_codes_survive_view_rounding"),
        ("fractional", "let base = n.div_euclid(d);", "let base = n / d;", "adjacent_codes_survive_view_rounding"),
    ],
}


def exercise(root, package, suite, variant):
    crate = ROOT / package
    name = "transit_" + package.replace("/", "_").replace("-", "_")
    shutil.copytree(crate / "src", root / "src", dirs_exist_ok=True)
    shutil.copyfile(crate / "README.md", root / "README.md")
    if variant:
        module, old, new, witness = variant
        file = root / "src" / (module + ".rs")
        text = file.read_text(encoding="utf8")
        if text.count(old) != 1:
            raise ValueError((module,old))
        file.write_text(text.replace(old,new),encoding="utf8")
    compiler = ["rustc", "--edition=2024", "-A", "warnings"]
    lib = root / f"lib{name}.rlib"
    subprocess.run([*compiler, "--crate-name", name, "--crate-type=rlib", root/"src/lib.rs", "-o",lib],check=True)
    exe = root/"test.exe"
    subprocess.run([*compiler, "--test", crate/"tests"/(suite+".rs"), "--extern",f"{name}={lib}", "-o",exe],check=True)
    run = subprocess.run([exe, "--exact", witness] if variant else [exe],text=True,capture_output=True)
    if variant:
        if (run.returncode != 101 or f"test {witness} ... FAILED" not in run.stdout
                or "overflow" in run.stdout or "assertion" not in run.stdout):
            raise RuntimeError((variant,run.stdout,run.stderr))
    else:
        run.check_returncode()


if __name__=="__main__":
    for (path, suite), variants in CASES.items():
        with TemporaryDirectory() as folder:
            for case in [None, *variants]:
                exercise(Path(folder),path,suite,case)
                print(path,suite,case and case[1],flush=True)
