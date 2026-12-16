/// log2(e). Equal to `core::f32::consts::LOG2_E`, written out here as the record asks.
#[allow(clippy::approx_constant)] // The literal is the rule (ADR 0055 2.2); a test checks it against core's.
pub const LOG2_E: f32 = 1.442_695;

/// log2(10). Equal to `core::f32::consts::LOG2_10`.
#[allow(clippy::approx_constant)] // The literal is the rule (ADR 0055 2.2); a test checks it against core's.
pub const LOG2_10: f32 = 3.321_928;

/// log2(e) as the correctly rounded `f64`. Equal to `core::f64::consts::LOG2_E`.
#[allow(clippy::approx_constant)] // The literal is the rule (ADR 0055 2.2); a test checks it against core's.
pub const LOG2_E_F64: f64 = 1.442_695_040_888_963_4;

/// log2(10) as the correctly rounded `f64`. Equal to `core::f64::consts::LOG2_10`.
#[allow(clippy::approx_constant)] // The literal is the rule (ADR 0055 2.2); a test checks it against core's.
pub const LOG2_10_F64: f64 = 3.321_928_094_887_362;
