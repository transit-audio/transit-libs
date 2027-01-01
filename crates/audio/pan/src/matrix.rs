use crate::{H, Layout, Speaker};
use Speaker::*;

/// Maximum number of channels on either axis, including LFE and heights.
pub const MAX_CHANNELS: usize = 16;
const ABSENT: usize = MAX_CHANNELS;

/// Linear amplitude gains for one destination, before any consumer scaling.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Headroom {
    /// Exact absolute row sum. Identical unit inputs attain this bound.
    pub coherent: f64,
    /// Correctly rounded RMS gain for equal-power uncorrelated inputs.
    /// Does not bound peaks.
    pub incoherent_rms: f64,
}

/// Destination rows by source columns. No normalization or headroom adjustment.
#[derive(Clone, Debug, PartialEq)]
pub struct Matrix {
    rows: [[f32; MAX_CHANNELS]; MAX_CHANNELS],
    sources: usize,
    destinations: usize,
}

struct Index([usize; Speaker::COUNT]);
impl Index {
    const fn new(layout: Layout) -> Self {
        let mut slots = [ABSENT; Speaker::COUNT];
        let speakers = layout.speakers();
        let mut i = 0;
        while i < speakers.len() {
            slots[speakers[i] as usize] = i;
            i += 1;
        }
        Self(slots)
    }
    const fn has(&self, s: Speaker) -> bool {
        self.0[s as usize] != ABSENT
    }
}

impl Matrix {
    /// Resolve the entire table. Can be evaluated at compile time.
    pub const fn new(source: Layout, destination: Layout) -> Self {
        let dst = Index::new(destination);
        let speakers = source.speakers();
        let mut table = Self { rows: [[0.0; MAX_CHANNELS]; MAX_CHANNELS], sources: speakers.len(), destinations: destination.speakers().len() };
        let mut i = 0;
        while i < speakers.len() {
            let role = speakers[i];
            if dst.has(role) {
                table.rows[dst.0[role as usize]][i] = 1.0;
            } else if !role.is_lfe() {
                let routes = routes(role, &dst);
                let mut j = 0;
                while j < routes.len() {
                    if let Some((to, gain)) = routes[j] {
                        table.rows[dst.0[to as usize]][i] = gain;
                    }
                    j += 1;
                }
            }
            i += 1;
        }
        table
    }

    /// Query one row without modifying its coefficients.
    pub fn headroom(&self, destination: usize) -> Option<Headroom> {
        let mut coherent = 0.0;
        let mut power = 0.0;
        for &value in self.row(destination)? {
            let g = f64::from(value);
            coherent += g.abs();
            power += g * g;
        }
        Some(Headroom { coherent, incoherent_rms: crate::math::sqrt(power) })
    }

    /// Number of active source columns.
    pub const fn source_count(&self) -> usize {
        self.sources
    }
    /// Number of active destination rows.
    pub const fn destination_count(&self) -> usize {
        self.destinations
    }
    /// Active sources only. Out-of-range destinations return None.
    pub fn row(&self, destination: usize) -> Option<&[f32]> {
        self.rows[..self.destinations].get(destination).map(|r| &r[..self.sources])
    }
    /// Checked, zero-based destination and source indices.
    pub fn coefficient(&self, destination: usize, source: usize) -> Option<f32> {
        self.row(destination)?.get(source).copied()
    }
    /// Copy the table including positive-zero padding.
    pub fn copy_to(&self, output: &mut [[f32; MAX_CHANNELS]; MAX_CHANNELS]) {
        *output = self.rows;
    }
}

type Routes = [Option<(Speaker, f32)>; 2];
const fn one(to: Speaker, gain: f32) -> Routes {
    [Some((to, gain)), None]
}
const fn pair(a: Speaker, b: Speaker, gain: f32) -> Routes {
    [Some((a, gain)), Some((b, gain))]
}

const fn stereo(role: Speaker) -> (f32, f32) {
    match role {
        L | Lc | Lw => (1.0, 0.0),
        R | Rc | Rw => (0.0, 1.0),
        C => (H, H),
        Cs => (0.5, 0.5),
        Lfe => (0.0, 0.0),
        Ls | Lrs | Lss | Ltf | Ltr | Ltm => (H, 0.0),
        Rs | Rrs | Rss | Rtf | Rtr | Rtm => (0.0, H),
    }
}
impl Speaker {
    /// Direct left and right coefficients for stereo monitoring.
    pub const fn stereo_fold(self) -> (f32, f32) {
        stereo(self)
    }
}

// Only unmatched, non-LFE speakers reach this function.
const fn routes(s: Speaker, d: &Index) -> Routes {
    if !d.has(L) {
        return one(
            C,
            match s {
                L | R | Lc | Rc | Lw | Rw | Cs => H,
                _ => 0.5,
            },
        );
    }
    let (front, surround, side, rear, top_front, top_middle, top_rear) = match s {
        Ls | Lc | Lw | Lss | Lrs | Ltf | Ltm | Ltr => (L, Ls, Lss, Lrs, Ltf, Ltm, Ltr),
        _ => (R, Rs, Rss, Rrs, Rtf, Rtm, Rtr),
    };
    match s {
        C => pair(L, R, H),
        Lc | Rc | Lw | Rw => one(front, 1.0),
        Cs if d.has(Lrs) => pair(Lrs, Rrs, H),
        Cs if d.has(Ls) => pair(Ls, Rs, H),
        Cs => pair(L, R, 0.5),
        Ls | Rs if d.has(side) => one(side, 1.0),
        Lss | Rss | Lrs | Rrs if d.has(surround) => one(surround, 1.0),
        Ls | Rs | Lss | Rss | Lrs | Rrs if d.has(Cs) => one(Cs, H),
        Ls | Rs | Lss | Rss | Lrs | Rrs => one(front, H),
        Ltm | Rtm if d.has(top_front) => pair(top_front, top_rear, H),
        Ltf | Rtf | Ltr | Rtr if d.has(top_middle) => one(top_middle, H),
        Ltm | Rtm if d.has(side) => one(side, H),
        Ltr | Rtr if d.has(rear) => one(rear, H),
        Ltm | Rtm | Ltr | Rtr if d.has(surround) => one(surround, H),
        Ltf | Rtf | Ltm | Rtm | Ltr | Rtr => one(front, H),
        L | R | Lfe => unreachable!(),
    }
}
