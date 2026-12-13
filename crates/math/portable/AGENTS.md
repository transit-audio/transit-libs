# Portable primitives

Follow [0001](docs/adr/0001-portable-arithmetic.md). Admit only general-purpose
primitives and constants. Preserve exact literals, exponentiation order and
explicit fusion. For each wrapper add bit tables, identities and measured ULP
cases. Inspect backend features in external consumers before changing the pin.
