/// L/R are fronts. Suffixes s, rs, ss, c, w mean surround, rear, side,
/// inner and wide. Cs is center surround. Top pairs use tf, tr and tm
/// for front, rear and middle. Lfe is the effects channel.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Speaker {
    L,
    R,
    C,
    Lfe,
    Ls,
    Rs,
    Cs,
    Lrs,
    Rrs,
    Lss,
    Rss,
    Lc,
    Rc,
    Lw,
    Rw,
    Ltf,
    Rtf,
    Ltr,
    Rtr,
    Ltm,
    Rtm,
}
impl Speaker {
    pub(crate) const COUNT: usize = Self::Rtm as usize + 1;
    pub const fn is_lfe(self) -> bool {
        matches!(self, Self::Lfe)
    }
}

/// Canonical speaker order. Numbers denote bed, LFE and optional height counts.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Layout {
    Mono,
    Stereo,
    Lcr,
    Quad,
    Lcrs,
    FiveZero,
    FiveOne,
    FiveZeroTwo,
    FiveOneTwo,
    FiveZeroFour,
    FiveOneFour,
    SixZero,
    SixOne,
    CinemaSevenZero,
    CinemaSevenOne,
    SevenZero,
    SevenOne,
    SevenZeroTwo,
    SevenOneTwo,
    SevenZeroFour,
    SevenOneFour,
    SevenZeroSix,
    SevenOneSix,
    NineZeroFour,
    NineOneFour,
    NineZeroSix,
    NineOneSix,
}
impl Layout {
    /// All supported layouts in table order.
    pub const ALL: [Self; 27] = [
        Self::Mono,
        Self::Stereo,
        Self::Lcr,
        Self::Quad,
        Self::Lcrs,
        Self::FiveZero,
        Self::FiveOne,
        Self::FiveZeroTwo,
        Self::FiveOneTwo,
        Self::FiveZeroFour,
        Self::FiveOneFour,
        Self::SixZero,
        Self::SixOne,
        Self::CinemaSevenZero,
        Self::CinemaSevenOne,
        Self::SevenZero,
        Self::SevenOne,
        Self::SevenZeroTwo,
        Self::SevenOneTwo,
        Self::SevenZeroFour,
        Self::SevenOneFour,
        Self::SevenZeroSix,
        Self::SevenOneSix,
        Self::NineZeroFour,
        Self::NineOneFour,
        Self::NineZeroSix,
        Self::NineOneSix,
    ];

    pub const fn speakers(self) -> &'static [Speaker] {
        use Speaker::*;
        match self {
            Self::Mono => &[C],
            Self::Stereo => &[L, R],
            Self::Lcr => &[L, R, C],
            Self::Quad => &[L, R, Ls, Rs],
            Self::Lcrs => &[L, R, C, Cs],
            Self::FiveZero => &[L, R, C, Ls, Rs],
            Self::FiveOne => &[L, R, C, Lfe, Ls, Rs],
            Self::FiveZeroTwo => &[L, R, C, Ls, Rs, Ltm, Rtm],
            Self::FiveOneTwo => &[L, R, C, Lfe, Ls, Rs, Ltm, Rtm],
            Self::FiveZeroFour => &[L, R, C, Ls, Rs, Ltf, Rtf, Ltr, Rtr],
            Self::FiveOneFour => &[L, R, C, Lfe, Ls, Rs, Ltf, Rtf, Ltr, Rtr],
            Self::SixZero => &[L, R, C, Ls, Rs, Cs],
            Self::SixOne => &[L, R, C, Lfe, Ls, Rs, Cs],
            Self::CinemaSevenZero => &[L, R, C, Ls, Rs, Lc, Rc],
            Self::CinemaSevenOne => &[L, R, C, Lfe, Ls, Rs, Lc, Rc],
            Self::SevenZero => &[L, R, C, Lrs, Rrs, Lss, Rss],
            Self::SevenOne => &[L, R, C, Lfe, Lrs, Rrs, Lss, Rss],
            Self::SevenZeroTwo => &[L, R, C, Lrs, Rrs, Lss, Rss, Ltm, Rtm],
            Self::SevenOneTwo => &[L, R, C, Lfe, Lrs, Rrs, Lss, Rss, Ltm, Rtm],
            Self::SevenZeroFour => &[L, R, C, Lrs, Rrs, Lss, Rss, Ltf, Rtf, Ltr, Rtr],
            Self::SevenOneFour => &[L, R, C, Lfe, Lrs, Rrs, Lss, Rss, Ltf, Rtf, Ltr, Rtr],
            Self::SevenZeroSix => &[L, R, C, Lrs, Rrs, Lss, Rss, Ltf, Rtf, Ltr, Rtr, Ltm, Rtm],
            Self::SevenOneSix => &[L, R, C, Lfe, Lrs, Rrs, Lss, Rss, Ltf, Rtf, Ltr, Rtr, Ltm, Rtm],
            Self::NineZeroFour => &[L, R, C, Lrs, Rrs, Lw, Rw, Lss, Rss, Ltf, Rtf, Ltr, Rtr],
            Self::NineOneFour => &[L, R, C, Lfe, Lrs, Rrs, Lw, Rw, Lss, Rss, Ltf, Rtf, Ltr, Rtr],
            Self::NineZeroSix => &[L, R, C, Lrs, Rrs, Lw, Rw, Lss, Rss, Ltf, Rtf, Ltr, Rtr, Ltm, Rtm],
            Self::NineOneSix => &[L, R, C, Lfe, Lrs, Rrs, Lw, Rw, Lss, Rss, Ltf, Rtf, Ltr, Rtr, Ltm, Rtm],
        }
    }
    /// Zero-based index within the layout.
    pub const fn lfe_index(self) -> Option<usize> {
        let roles = self.speakers();
        let mut i = 0;
        while i < roles.len() {
            if roles[i].is_lfe() {
                return Some(i);
            }
            i += 1;
        }
        None
    }
}
