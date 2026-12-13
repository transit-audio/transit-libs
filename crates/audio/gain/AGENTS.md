# Gain and pan

Follow [0001](docs/adr/0001-gain-and-pan.md). Preserve the numeric cap parameter.
Keep the three named caps only in tests. Keep conversion factors in `consts`.
Use portable primitives and preserve single narrowing, monotonicity, midpoint
tests and pan endpoints. Keep processing allocation-free, safe and `no_std`.
