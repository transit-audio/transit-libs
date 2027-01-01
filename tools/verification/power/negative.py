"""Negative control. Deliberately contract the final log operation in a temporary copy."""
import hashlib
import tempfile
import subprocess
from pathlib import Path

from probe import HERE, dsp, host, root

base = root / "base"
lib = base / host / "release"
trace = (base / "trace.txt").read_text(encoding="ascii")
source = (HERE / "kernel.rs").read_text(encoding="utf8")
line, = (s for s in source.splitlines() if "e + t *" in s)
mutant = source.replace(line, line[:-1].replace("e + t * (", "t.mul_add(") + ", e)")
with tempfile.TemporaryDirectory(dir=root) as d:
    folder = Path(d)
    path = folder / "kernel.rs"
    path.write_text(mutant, encoding="utf8")
    runner = folder / "check.rs"
    runner.write_text("""
mod kernel;
fn main() {
    for line in std::io::stdin().lines() {
        let row = line.unwrap();
        if row.starts_with("1 0 ") {
            let (input, _) = row.rsplit_once(' ').unwrap();
            let word = input.split_whitespace().nth(3).unwrap();
            let x = f32::from_bits(u32::from_str_radix(word,16).unwrap());
            let y=kernel::scalar::<{kernel::LOG},{kernel::FAST}>(x,0.);
            println!("{input} {:08x}",if y.is_nan(){0x7fc00000}else{y.to_bits()});
        } else { println!("{row}"); }
    }
}
""", encoding="ascii")
    exe = folder / ("check.exe" if host.endswith("msvc") else "check")
    command = ["rustc", "--edition", "2024", "-O", "-Adead_code", runner,
                    "-L", f"dependency={lib/'deps'}", "--extern",
                    f"transit_math_portable={lib/'libtransit_math_portable.rlib'}",
                    "-o", exe]
    path.write_text(source, encoding="utf8")
    subprocess.run(command, check=True)
    control = subprocess.run([exe], text=True, capture_output=True, input=trace, check=True)
    dsp.compare(trace, control.stdout, "control")
    path.write_text(mutant, encoding="utf8")
    subprocess.run(command, check=True)
    result = subprocess.run([exe], text=True, capture_output=True, input=trace, check=True)
    assert hashlib.sha256(trace.encode()).digest() != hashlib.sha256(result.stdout.encode()).digest()
    try:
        dsp.compare(trace, result.stdout, "fused mutant")
    except ValueError as failure:
        print(failure)
    else:
        raise AssertionError("mutant survived")
