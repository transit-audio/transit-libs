# 0001 · Finite magnitudes

Accept any slice of linear binary32 samples. Return the greatest finite
absolute value without clipping. Exclude both infinities and every NaN.
Return positive zero for empty, all-excluded and zero-only inputs.
Preserve subnormals. No allocation, state, format conversion or dispatch.

Clearing the sign gives unsigned words ordered by magnitude. Words at
or above positive infinity are excluded. Returning the winning word
preserves its exact bits and avoids sensitivity to floating-point modes.
A floating-point scan supplies a separate test oracle. Compare partitions,
all exponent fields, signs, offset slices and exceptional values.

Keep channel linking and meter ballistics with the caller. An oversampled
true peak requires different input history and a reconstruction filter.
Revisit before adding a stateful operation or changing exceptional cases.
