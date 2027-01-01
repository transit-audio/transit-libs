/// L/R are fronts. Suffixes s, rs, ss, c, w mean surround, rear, side,
/// inner and wide. Cs is center surround. Top pairs use tf, tr and tm
/// for front, rear and middle. Lfe is the effects channel.
/// New roles may be appended. Existing discriminants are stable.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum Speaker {
    /// Front left.
    L,
    /// Front right.
    R,
    /// Front center.
    C,
    /// Low-frequency effects.
    Lfe,
    /// Left surround.
    Ls,
    /// Right surround.
    Rs,
    /// Center surround.
    Cs,
    /// Left rear surround.
    Lrs,
    /// Right rear surround.
    Rrs,
    /// Left side surround.
    Lss,
    /// Right side surround.
    Rss,
    /// Left inner front.
    Lc,
    /// Right inner front.
    Rc,
    /// Left wide front.
    Lw,
    /// Right wide front.
    Rw,
    /// Top front left.
    Ltf,
    /// Top front right.
    Rtf,
    /// Top rear left.
    Ltr,
    /// Top rear right.
    Rtr,
    /// Top middle left.
    Ltm,
    /// Top middle right.
    Rtm,
}
impl Speaker {
    pub(crate) const COUNT: usize = Self::Rtm as usize + 1;
    /// Whether this role carries low-frequency effects.
    pub const fn is_lfe(self) -> bool {
        matches!(self, Self::Lfe)
    }
}

/// Canonical speaker order. Numbers denote bed, LFE and optional height counts.
/// New layouts may be appended. Existing discriminants are stable.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum Layout {
    /// Mono center.
    Mono,
    /// Stereo front pair.
    Stereo,
    /// Left, center and right in canonical L/R/C order.
    Lcr,
    /// Front and surround pairs.
    Quad,
    /// Three fronts and a center surround.
    Lcrs,
    /// 5.0 with generic surrounds.
    FiveZero,
    /// 5.1 with generic surrounds.
    FiveOne,
    /// 5.0.2 with generic surrounds and top middle.
    FiveZeroTwo,
    /// 5.1.2 with generic surrounds and top middle.
    FiveOneTwo,
    /// 5.0.4 with generic surrounds and top front and rear.
    FiveZeroFour,
    /// 5.1.4 with generic surrounds and top front and rear.
    FiveOneFour,
    /// 6.0 with generic and center surrounds.
    SixZero,
    /// 6.1 with generic and center surrounds.
    SixOne,
    /// 7.0 with cinema inner fronts and generic surrounds.
    CinemaSevenZero,
    /// 7.1 with cinema inner fronts and generic surrounds.
    CinemaSevenOne,
    /// 7.0 with side and rear surrounds.
    SevenZero,
    /// 7.1 with side and rear surrounds.
    SevenOne,
    /// 7.0.2 with side and rear surrounds and top middle.
    SevenZeroTwo,
    /// 7.1.2 with side and rear surrounds and top middle.
    SevenOneTwo,
    /// 7.0.4 with side and rear surrounds and top front and rear.
    SevenZeroFour,
    /// 7.1.4 with side and rear surrounds and top front and rear.
    SevenOneFour,
    /// 7.0.6 with side and rear surrounds and all three height pairs.
    SevenZeroSix,
    /// 7.1.6 with side and rear surrounds and all three height pairs.
    SevenOneSix,
    /// 9.0.4 with wide fronts, side and rear surrounds and top front and rear.
    NineZeroFour,
    /// 9.1.4 with wide fronts, side and rear surrounds and top front and rear.
    NineOneFour,
    /// 9.0.6 with wide fronts, side and rear surrounds and all three height pairs.
    NineZeroSix,
    /// 9.1.6 with wide fronts, side and rear surrounds and all three height pairs.
    NineOneSix,
}
impl Layout {
    /// All supported layouts in table order.
    pub const ALL: &'static [Self] = &[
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

    /// Active roles in canonical channel order.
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
