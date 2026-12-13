# 0002 · Small transforms

**Proposed only.** [0001](0001-fourier-transforms.md) still excludes 64 and 128.
Short analysis windows need their own frequency grid. Padding changes that grid.

Consider lowering the public minimum to 64 in a separate change. Verify the
internal 32-point complex path for 64 real inputs. Require independent DFT
references, hashes and round trips for all 16 added combinations, unchanged
bits for the original 96, table reuse, scratch bounds, rejection behavior,
allocation checks and benchmarks. Review callers relying on rejection before
changing the contract. Defer if any existing result changes.
