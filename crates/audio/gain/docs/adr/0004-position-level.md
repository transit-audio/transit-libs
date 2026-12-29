# 0004 · Check pan position and level at ingress

Extend [0003](0003-setup.md). A NaN passed to the raw functions looks like
a valid center position or silence. Let the caller distinguish these cases
before applying a setting. Return the original value or None, with no
allocation, substitution or new validation on the sample path.

Accept a finite f32 position in [-1, 1] and any finite f64 dB level. A
position outside the normalized interval is malformed. A level outside
the conversion range still has defined floor and cap behavior. Preserve
negative zero. Check the law and cap independently. Callers using negative
infinity as a mute sentinel must handle that convention before validation.

Keep raw saturation and NaN behavior for existing consumers. A second
conversion API or a tagged control type would duplicate existing operations.
Widen f32 levels exactly for validation and keep the original for conversion.
Tests distinguish nonfinite values from silent levels and pin adjacent
endpoints and unvalidated behavior. Revisit if a consumer needs distinct
error reasons or a different position domain.
