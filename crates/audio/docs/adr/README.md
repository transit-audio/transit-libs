# Audio decisions

Amplitude conventions belong here because amplitude and power ratios use
different decibel factors. Keep related pan laws with gain while both share
one independent consumer API. Reconsider separation if their dependencies diverge.

See [gain and pan rounding](../../gain/docs/adr/0001-gain-and-pan.md)
and the [original decision](../../../math/docs/adr/0002-gain-and-pan.md).

[Caller-owned sinc tables](0001-reader.md) covers fractional audio reads.
