//! Piece kinds and promotion mappings for chu shogi.

// 規則参照: chu-shogi.md 第4条（成駒を含む29駒種）。
/// Total number of distinct piece kinds including promoted-only kinds (`29`).
pub const PIECE_KIND_COUNT: usize = 29;

// 規則参照: chu-shogi.md 第9条・第10条（29駒種と動き・成り対応）。
/// All 29 chu shogi piece kinds, covering 21 starting kinds and 8 promoted-only kinds.
///
/// [`PieceKind::King`] and [`PieceKind::CrownPrince`] are the royal pieces. The last eight
/// variants ([`Self::CrownPrince`] through [`Self::SoaringEagle`]) exist on the board only as
/// promoted pieces and cannot be constructed as unpromoted [`PieceCode`](super::PieceCode) values.
///
/// # Examples
///
/// ```
/// use minase_core::PieceKind;
///
/// assert_eq!(PieceKind::Pawn.promoted(), Some(PieceKind::GoldGeneral));
/// assert_eq!(PieceKind::DrunkElephant.promoted(), Some(PieceKind::CrownPrince));
/// assert_eq!(PieceKind::CrownPrince.unpromoted(), Some(PieceKind::DrunkElephant));
/// assert!(!PieceKind::King.can_promote());
/// assert_eq!(PieceKind::from_index(PieceKind::Lion.index() as u8), Some(PieceKind::Lion));
/// ```
#[repr(u8)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum PieceKind {
    /// Pawn (*fuhyo*). Promotes to [`GoldGeneral`](Self::GoldGeneral).
    Pawn = 0,
    /// Go-between (*chunin*). Promotes to [`DrunkElephant`](Self::DrunkElephant).
    GoBetween,
    /// Lance (*kyosha*). Promotes to [`WhiteHorse`](Self::WhiteHorse).
    Lance,
    /// Reverse chariot (*hensha*). Promotes to [`Whale`](Self::Whale).
    ReverseChariot,
    /// Side mover (*ogyo*). Promotes to [`FreeBoar`](Self::FreeBoar).
    SideMover,
    /// Vertical mover (*shugyo*). Promotes to [`FlyingOx`](Self::FlyingOx).
    VerticalMover,
    /// Bishop (*kakugyo*). Promotes to [`DragonHorse`](Self::DragonHorse).
    Bishop,
    /// Rook (*hisha*). Promotes to [`DragonKing`](Self::DragonKing).
    Rook,
    /// Dragon horse (*ryuma*). Promotes to [`HornedFalcon`](Self::HornedFalcon).
    DragonHorse,
    /// Dragon king (*ryuo*). Promotes to [`SoaringEagle`](Self::SoaringEagle).
    DragonKing,
    /// Free king (*hon'o*, queen). Does not promote.
    FreeKing,
    /// King (*osho* / *gyokusho*); a royal piece. Does not promote.
    King,
    /// Drunk elephant (*suizo*). Promotes to [`CrownPrince`](Self::CrownPrince).
    DrunkElephant,
    /// Ferocious leopard (*mohyo*). Promotes to [`Bishop`](Self::Bishop).
    FerociousLeopard,
    /// Blind tiger (*moko*). Promotes to [`FlyingStag`](Self::FlyingStag).
    BlindTiger,
    /// Copper general (*dosho*). Promotes to [`SideMover`](Self::SideMover).
    CopperGeneral,
    /// Silver general (*ginsho*). Promotes to [`VerticalMover`](Self::VerticalMover).
    SilverGeneral,
    /// Gold general (*kinsho*). Promotes to [`Rook`](Self::Rook).
    GoldGeneral,
    /// Kirin (*kirin*). Promotes to [`Lion`](Self::Lion).
    Kirin,
    /// Phoenix (*ho'o*). Promotes to [`FreeKing`](Self::FreeKing).
    Phoenix,
    /// Lion (*shishi*). Does not promote.
    Lion,
    /// Crown prince (*taishi*, promoted [`DrunkElephant`](Self::DrunkElephant)); a royal piece.
    CrownPrince,
    /// White horse (*hakku*, promoted [`Lance`](Self::Lance)).
    WhiteHorse,
    /// Whale (*keigei*, promoted [`ReverseChariot`](Self::ReverseChariot)).
    Whale,
    /// Flying ox (*higyu*, promoted [`VerticalMover`](Self::VerticalMover)).
    FlyingOx,
    /// Free boar (*honcho*, promoted [`SideMover`](Self::SideMover)).
    FreeBoar,
    /// Flying stag (*hiroku*, promoted [`BlindTiger`](Self::BlindTiger)).
    FlyingStag,
    /// Horned falcon (*kakuo*, promoted [`DragonHorse`](Self::DragonHorse)).
    HornedFalcon,
    /// Soaring eagle (*hiju*, promoted [`DragonKing`](Self::DragonKing)).
    SoaringEagle,
}

impl PieceKind {
    /// All 29 piece kinds in discriminant order.
    pub const ALL: [Self; PIECE_KIND_COUNT] = [
        Self::Pawn,
        Self::GoBetween,
        Self::Lance,
        Self::ReverseChariot,
        Self::SideMover,
        Self::VerticalMover,
        Self::Bishop,
        Self::Rook,
        Self::DragonHorse,
        Self::DragonKing,
        Self::FreeKing,
        Self::King,
        Self::DrunkElephant,
        Self::FerociousLeopard,
        Self::BlindTiger,
        Self::CopperGeneral,
        Self::SilverGeneral,
        Self::GoldGeneral,
        Self::Kirin,
        Self::Phoenix,
        Self::Lion,
        Self::CrownPrince,
        Self::WhiteHorse,
        Self::Whale,
        Self::FlyingOx,
        Self::FreeBoar,
        Self::FlyingStag,
        Self::HornedFalcon,
        Self::SoaringEagle,
    ];

    /// Returns the `0..29` discriminant index for array lookup.
    #[inline]
    pub const fn index(self) -> usize {
        self as usize
    }

    /// Converts a `0..29` discriminant index into a [`PieceKind`], returning `None` if out of
    /// range.
    pub const fn from_index(index: u8) -> Option<Self> {
        if index < PIECE_KIND_COUNT as u8 {
            Some(Self::ALL[index as usize])
        } else {
            None
        }
    }

    // 規則参照: chu-shogi.md 第9条（成り対応表）。
    /// Returns the piece kind that `self` promotes to, or `None` if `self` cannot promote.
    pub const fn promoted(self) -> Option<Self> {
        match self {
            Self::Pawn => Some(Self::GoldGeneral),
            Self::GoBetween => Some(Self::DrunkElephant),
            Self::Lance => Some(Self::WhiteHorse),
            Self::ReverseChariot => Some(Self::Whale),
            Self::SideMover => Some(Self::FreeBoar),
            Self::VerticalMover => Some(Self::FlyingOx),
            Self::Bishop => Some(Self::DragonHorse),
            Self::Rook => Some(Self::DragonKing),
            Self::DragonHorse => Some(Self::HornedFalcon),
            Self::DragonKing => Some(Self::SoaringEagle),
            Self::DrunkElephant => Some(Self::CrownPrince),
            Self::FerociousLeopard => Some(Self::Bishop),
            Self::BlindTiger => Some(Self::FlyingStag),
            Self::CopperGeneral => Some(Self::SideMover),
            Self::SilverGeneral => Some(Self::VerticalMover),
            Self::GoldGeneral => Some(Self::Rook),
            Self::Kirin => Some(Self::Lion),
            Self::Phoenix => Some(Self::FreeKing),
            Self::FreeKing
            | Self::King
            | Self::Lion
            | Self::CrownPrince
            | Self::WhiteHorse
            | Self::Whale
            | Self::FlyingOx
            | Self::FreeBoar
            | Self::FlyingStag
            | Self::HornedFalcon
            | Self::SoaringEagle => None,
        }
    }

    /// Returns the unpromoted piece kind that promotes into `self`, or `None` if `self` never
    /// appears as a promoted piece.
    pub const fn unpromoted(self) -> Option<Self> {
        match self {
            Self::GoldGeneral => Some(Self::Pawn),
            Self::DrunkElephant => Some(Self::GoBetween),
            Self::WhiteHorse => Some(Self::Lance),
            Self::Whale => Some(Self::ReverseChariot),
            Self::FreeBoar => Some(Self::SideMover),
            Self::FlyingOx => Some(Self::VerticalMover),
            Self::DragonHorse => Some(Self::Bishop),
            Self::DragonKing => Some(Self::Rook),
            Self::HornedFalcon => Some(Self::DragonHorse),
            Self::SoaringEagle => Some(Self::DragonKing),
            Self::CrownPrince => Some(Self::DrunkElephant),
            Self::Bishop => Some(Self::FerociousLeopard),
            Self::FlyingStag => Some(Self::BlindTiger),
            Self::SideMover => Some(Self::CopperGeneral),
            Self::VerticalMover => Some(Self::SilverGeneral),
            Self::Rook => Some(Self::GoldGeneral),
            Self::Lion => Some(Self::Kirin),
            Self::FreeKing => Some(Self::Phoenix),
            Self::Pawn
            | Self::GoBetween
            | Self::Lance
            | Self::ReverseChariot
            | Self::King
            | Self::FerociousLeopard
            | Self::BlindTiger
            | Self::CopperGeneral
            | Self::SilverGeneral
            | Self::Kirin
            | Self::Phoenix => None,
        }
    }

    /// Returns `true` if this piece kind has a promoted form.
    #[inline]
    pub const fn can_promote(self) -> bool {
        self.promoted().is_some()
    }

    /// 成っていない状態で盤上に存在できる駒種かどうかを返す。
    pub(super) const fn can_exist_unpromoted(self) -> bool {
        !matches!(
            self,
            Self::CrownPrince
                | Self::WhiteHorse
                | Self::Whale
                | Self::FlyingOx
                | Self::FreeBoar
                | Self::FlyingStag
                | Self::HornedFalcon
                | Self::SoaringEagle
        )
    }
}
