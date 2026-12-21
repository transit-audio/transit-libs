use crate::{FitError, HORIZON_NS, Info, LOCAL_LIMIT, Observation, Quality, Snapshot};

pub(super) enum Mode {
    Normal,
    Step,
}

pub(super) struct Model {
    period: f64,
    offset: f64,
    residual: f64,
    quality: Quality,
}

struct Line {
    slope: f64,
    intercept: f64,
    max_error: f64,
}

pub(super) fn local(delta: i128) -> Result<f64, FitError> {
    if delta.abs() > LOCAL_LIMIT { Err(FitError::Arithmetic) } else { Ok(validated_delta(delta)) }
}

// Subtraction needs the wide domain. Once checked within ±2^40, both
// conversions are exact and can use the native signed conversion.
fn validated_delta(delta: i128) -> f64 {
    debug_assert!(delta.abs() <= LOCAL_LIMIT);
    delta as i64 as f64
}

// The first pass validates every coordinate. Later passes reconstruct the
// same exact integers, avoiding scratch arrays and any epoch-sized floats.
fn line(points: &[Observation], coordinates: impl Fn(&Observation) -> (i128, i128)) -> Result<Line, FitError> {
    let mut sx = 0.0;
    let mut sy = 0.0;
    for point in points {
        let (x, y) = coordinates(point);
        sx += local(x)?;
        sy += local(y)?;
    }
    let mx = sx / points.len() as f64;
    let my = sy / points.len() as f64;
    let mut spread = 0.0;
    let mut cross = 0.0;
    for point in points {
        let (x, y) = coordinates(point);
        let dx = validated_delta(x) - mx;
        let dy = validated_delta(y) - my;
        spread += dx * dx;
        cross += dx * dy;
    }
    if spread == 0.0 {
        return Err(FitError::ZeroSpread);
    }
    let slope = cross / spread;
    if !slope.is_finite() || slope <= 0.0 {
        return Err(FitError::InvalidSlope);
    }
    let intercept = my - slope * mx;
    let mut max_error = 0.0_f64;
    for point in points {
        let (x, y) = coordinates(point);
        max_error = max_error.max((validated_delta(y) - (intercept + slope * validated_delta(x))).abs());
    }
    Ok(Line { slope, intercept, max_error })
}

// Called only with at least three validated, ordered observations.
pub(super) fn model(points: &[Observation], mode: Mode) -> Result<Model, FitError> {
    let first = points[0];
    let ordinal = |p: &Observation| i128::from(p.first_frame) - i128::from(first.first_frame);
    let host = |p: &Observation| i128::from(p.host_ns) - i128::from(first.host_ns);
    let b = i128::from(first.backend_frame_ns);
    let c = i128::from(first.backend_callback_ns);
    let frames = line(points, |p| (ordinal(p), i128::from(p.backend_frame_ns) - b))?;
    let callbacks = line(points, |p| (i128::from(p.backend_callback_ns) - c, host(p)))?;
    let t = callbacks.slope;
    let period = frames.slope * t;
    let nominal = 1_000_000_000.0 / f64::from(first.nominal_hz);
    let allowed = 0.995..=1.005;
    if !allowed.contains(&(period / nominal)) || !allowed.contains(&t) {
        return Err(FitError::Rate);
    }
    // The step probe tests internal consistency of the two lines only.
    // Absolute placement is evaluated on the normal retry.
    let offset = match mode {
        Mode::Step => 0.0,
        Mode::Normal => callbacks.intercept + t * (local(b - c)? + frames.intercept),
    };
    let quality = points.iter().fold(Quality::Measured, |q, p| q.min(p.quality));
    let residual = if matches!(mode, Mode::Normal) && quality == Quality::BackendEstimate {
        let mut worst = 0.0_f64;
        for p in points {
            let delay = local(i128::from(p.backend_frame_ns) - i128::from(p.backend_callback_ns))?;
            let actual = validated_delta(host(p)) + t * delay;
            let predicted = offset + period * validated_delta(ordinal(p));
            worst = worst.max((actual - predicted).abs());
        }
        worst
    } else {
        callbacks.max_error + t * frames.max_error
    };
    if residual > 2_000_000.0 {
        return Err(FitError::Residual);
    }
    Ok(Model { period, offset, residual, quality })
}

pub(super) fn snapshot(points: &[Observation], revision: u64) -> Result<Snapshot, FitError> {
    let Model { period, offset, residual, quality } = model(points, Mode::Normal)?;
    let first = points[0];
    let last = points[points.len() - 1];
    let source_uncertainty_ns =
        if quality == Quality::Measured { points.iter().try_fold(0, |bound, p| Some(bound.max(p.source_uncertainty_ns?))) } else { None };
    // The rate checks above bound these positive quantities well within
    // the exact integer range of binary64.
    let horizon = HORIZON_NS as f64 / period;
    let whole = horizon as u64;
    let extra = whole + u64::from(horizon > whole as f64);
    let last_frame = last.end().and_then(|end| end.checked_add(extra)).ok_or(FitError::Arithmetic)?;
    let valid_until_ns = last.host_ns.checked_add(HORIZON_NS).ok_or(FitError::Arithmetic)?;
    let fs = period * 1_000_000.0;
    let fs_per_frame = fs as u64 + u64::from(fs - (fs as u64) as f64 >= 0.5);
    Ok(Snapshot(Info {
        key: first.key,
        revision,
        quality,
        source_uncertainty_ns,
        period_ns: period,
        offset_ns: offset,
        residual_ns: residual,
        first_frame: first.first_frame,
        host_origin_ns: first.host_ns,
        observed_frame: last.first_frame,
        last_frame,
        observed_at_ns: last.host_ns,
        valid_until_ns,
        fs_per_frame,
        span_ns: last.host_ns - first.host_ns,
    }))
}
