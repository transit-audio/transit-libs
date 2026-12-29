# 0003 · Validate control settings at setup

Extend [0002](0002-independent-evaluation.md). Keep numeric parameters and
the existing arithmetic. Callers can validate a finite cap <= 200 dB and
one of the four documented balance laws before accepting a configuration.
This range check does not extend the accuracy qualification in [0001](0001-gain-and-pan.md).

Return the original number or None. New parameter types would duplicate the
numeric interface. Checking every frame would repeat setup work. Remove the
debug assertion so raw calls always evaluate the same minimum or power,
even for unsupported parameters. NaN caps leave the level uncapped and
out-of-domain results can be infinite or NaN. No fallback law is implied.

Existing valid calls need no migration. Check new configuration at ingress.
Test signed zeros, boundaries, exceptional words and agreement with existing
calls in both profiles. Revisit if consumers require type-enforced validation.
