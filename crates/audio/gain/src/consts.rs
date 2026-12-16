/// 20·log10(2): decibels per doubling (the `6.020_6` of ADR 0053). `dB = LOG2_TO_DB · log2(gain)`.
pub const LOG2_TO_DB: f32 = 6.020_6;

/// log2(10)/20, the reciprocal of [`LOG2_TO_DB`]: `gain = exp2(dB · DB_TO_LOG2)`.
pub const DB_TO_LOG2: f32 = 0.166_096_4;

/// 20·log10(2) as the correctly rounded `f64`: the gain module's `gain_to_db` factor.
pub const LOG2_TO_DB_F64: f64 = 6.020_599_913_279_624;

/// log2(10)/20 as the correctly rounded `f64` (relative error 5.0e-17): the gain module's
/// `db_to_gain` factor (ADR 0055, 2.9).
pub const DB_TO_LOG2_F64: f64 = 0.166_096_404_744_368_13;
