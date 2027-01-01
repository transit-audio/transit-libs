"""Local exhaustive run using the portable archive built by probe.py."""
from pathlib import Path
import os
import subprocess
import sys

here = Path(__file__).resolve().parent
root = here.parents[2]
host = subprocess.check_output(["rustc", "-vV"], text=True).split("host: ")[1].splitlines()[0]
base = root / "target" / "power" / host
lib = base / "base" / host / "release"


def build(name):
    exe = base / (name + (".exe" if os.name == "nt" else ""))
    subprocess.run(["rustc", "-O", "--edition", "2024", here / (name+".rs"),
                    "-L", f"dependency={lib/'deps'}", "--extern",
                    f"transit_math_portable={lib/'libtransit_math_portable.rlib'}",
                    "-o", exe], check=True)
    return exe


if __name__ == "__main__":
    if "--alternatives" in sys.argv:
        subprocess.run([build("alternatives")], check=True)
    else:
        exe = build("exhaustive")
        print("kernel tier low high words relMax absMax maxSteps unitMax belowNormal "
              "aboveMax back [relWord absWord stepsWord unitWord]", flush=True)
        for k in (0, 1, 2, 11, 3, 12, 5, 6, 7, 8, 9, 10):
            subprocess.run([exe, str(k)], check=True)
