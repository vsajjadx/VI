#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Rgba {
    pub const fn hex(v: u32) -> Self {
        Self {
            r: (v >> 16) as u8,
            g: (v >> 8) as u8,
            b: v as u8,
            a: 255,
        }
    }

    pub const fn with_alpha(self, a: u8) -> Self {
        Self { a, ..self }
    }

    pub fn alpha(self, a: f32) -> Self {
        Self {
            a: (a.clamp(0.0, 1.0) * 255.0).round() as u8,
            ..self
        }
    }

    pub const fn pack(self) -> u32 {
        self.r as u32 | (self.g as u32) << 8 | (self.b as u32) << 16 | (self.a as u32) << 24
    }

    pub const fn unpack(v: u32) -> Self {
        Self {
            r: v as u8,
            g: (v >> 8) as u8,
            b: (v >> 16) as u8,
            a: (v >> 24) as u8,
        }
    }

    pub fn mix_srgb(self, other: Rgba, t: f32) -> Rgba {
        let m = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
        Rgba {
            r: m(self.r, other.r),
            g: m(self.g, other.g),
            b: m(self.b, other.b),
            a: m(self.a, other.a),
        }
    }

    pub fn relative_luminance(self) -> f64 {
        let l = |c: u8| srgb_to_linear_f64(c as f64 / 255.0);
        0.2126 * l(self.r) + 0.7152 * l(self.g) + 0.0722 * l(self.b)
    }
}

pub fn srgb_to_linear_f64(c: f64) -> f64 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

pub fn contrast_ratio(a: Rgba, b: Rgba) -> f64 {
    let (la, lb) = (a.relative_luminance(), b.relative_luminance());
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

/// The identity of Suspect 3.0.0, the launcher's (design system v2 §7.1): ink, night blue, ice blue and cold white.
/// The names are the ones the painters already use; `SUNSET_*` is the accent's gradient.
pub mod vd {
    use super::Rgba;

    pub const SURFACE_VOID: Rgba = Rgba::hex(0x020307);
    pub const SURFACE_BASE: Rgba = Rgba::hex(0x050C16);
    pub const SURFACE_RAISED: Rgba = Rgba::hex(0x091727);
    pub const SURFACE_OVERLAY: Rgba = Rgba::hex(0x0E223B);
    pub const SURFACE_HOVER: Rgba = Rgba::hex(0x132F52);

    pub const TEXT_PRIMARY: Rgba = Rgba::hex(0xF8FAFF);
    pub const TEXT_SECONDARY: Rgba = Rgba::hex(0xC3D1E4);
    pub const TEXT_TERTIARY: Rgba = Rgba::hex(0x93A3BB);
    pub const TEXT_DISABLED: Rgba = Rgba::hex(0x6F8BA8);

    pub const BORDER_HAIRLINE: Rgba = Rgba::hex(0x2A3C55);
    pub const BORDER_STRONG: Rgba = Rgba::hex(0x3A4D68);
    pub const BORDER_CONTROL: Rgba = Rgba::hex(0x6F8BA8);
    pub const BORDER_CONTROL_GLASS: Rgba = Rgba::hex(0x8AA3BE);
    /// The 1 px rim of a panel or a notice, ice blue at 60 %, and the lighter line inside its top edge.
    pub const BORDER_ICE: Rgba = ACCENT_CYAN.with_alpha(0x99);
    pub const BORDER_ICE_TOP: Rgba = TEXT_PRIMARY.with_alpha(0x40);

    pub const FOCUS_RING: Rgba = ACCENT_CYAN;

    pub const ACCENT_SUNSET: Rgba = ACCENT_CYAN;
    pub const ACCENT_CORAL: Rgba = STATUS_DANGER;
    pub const ACCENT_MAGENTA: Rgba = Rgba::hex(0x5FA9D6);
    pub const ACCENT_CYAN: Rgba = Rgba::hex(0x9AE2FF);
    pub const ON_ACCENT: Rgba = SURFACE_VOID;

    pub const SUNSET_STOPS: [Rgba; 3] = [ACCENT_CYAN, Rgba::hex(0x7DC6EB), ACCENT_MAGENTA];
    pub const SUNSET_ANGLE_DEG: f32 = 135.0;

    pub const STATUS_SUCCESS: Rgba = ACCENT_CYAN;
    pub const STATUS_INFO: Rgba = ACCENT_MAGENTA;
    pub const STATUS_WARNING: Rgba = Rgba::hex(0xF2D29B);
    pub const STATUS_DANGER: Rgba = Rgba::hex(0xF2A0A8);
    pub const STATUS_DANGER_TEXT: Rgba = STATUS_DANGER;
    pub const STATUS_EXPERIMENTAL: Rgba = Rgba::hex(0xCCDDF3);

    pub const GLASS_DIM: f32 = 0.35;
    pub const GLASS_TINT_SHEET: Rgba = SURFACE_RAISED.with_alpha(219);
    pub const GLASS_TINT_FULL: Rgba = SURFACE_BASE.with_alpha(219);
    pub const GLASS_TINT_ALPHA: f32 = 0.86;
    pub const GLASS_EDGE: Rgba = TEXT_PRIMARY.with_alpha(20);
    pub const GLASS_WORST_CASE: Rgba = Rgba::hex(0x19293F);
    pub const SHEEN_MIN: f32 = 0.04;
    pub const SHEEN_MAX: f32 = 0.10;
    pub const FOCUS_FILL: Rgba = ACCENT_CYAN.with_alpha(26);
    pub const FOCUS_GLOW: Rgba = ACCENT_CYAN.with_alpha(89);
    pub const PLAY_GLOW: Rgba = ACCENT_CYAN.with_alpha(89);

    pub const RADIUS_XS: f32 = 6.0;
    pub const RADIUS_S: f32 = 10.0;
    pub const RADIUS_M: f32 = 14.0;
    pub const RADIUS_L: f32 = 20.0;
    pub const RADIUS_PILL: f32 = 999.0;
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpringToken {
    pub name: &'static str,
    pub k: f64,
    pub zeta: f64,
}

pub const SPRING_FOCUS: SpringToken = SpringToken {
    name: "vd.spring.focus",
    k: 1400.0,
    zeta: 1.0,
};
pub const SPRING_SNAP: SpringToken = SpringToken {
    name: "vd.spring.snap",
    k: 900.0,
    zeta: 0.82,
};
pub const SPRING_TOGGLE: SpringToken = SpringToken {
    name: "vd.spring.toggle",
    k: 1000.0,
    zeta: 0.70,
};
pub const SPRING_SHEET: SpringToken = SpringToken {
    name: "vd.spring.sheet",
    k: 380.0,
    zeta: 0.90,
};
pub const SPRING_TOAST: SpringToken = SpringToken {
    name: "vd.spring.toast",
    k: 520.0,
    zeta: 0.72,
};
pub const SPRING_PAGE: SpringToken = SpringToken {
    name: "vd.spring.page",
    k: 260.0,
    zeta: 1.0,
};
pub const SPRING_GENTLE: SpringToken = SpringToken {
    name: "vd.spring.gentle",
    k: 170.0,
    zeta: 1.0,
};

pub const SPRINGS: [SpringToken; 7] = [
    SPRING_FOCUS,
    SPRING_SNAP,
    SPRING_TOGGLE,
    SPRING_SHEET,
    SPRING_TOAST,
    SPRING_PAGE,
    SPRING_GENTLE,
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TypeToken {
    pub size: f32,
    pub line: f32,
    pub semibold: bool,
}

pub mod ty {
    use super::TypeToken;

    pub const DISPLAY: TypeToken = TypeToken {
        size: 48.0,
        line: 52.0,
        semibold: true,
    };
    pub const TITLE_L: TypeToken = TypeToken {
        size: 28.0,
        line: 34.0,
        semibold: true,
    };
    pub const TITLE_M: TypeToken = TypeToken {
        size: 21.0,
        line: 28.0,
        semibold: true,
    };
    pub const LABEL: TypeToken = TypeToken {
        size: 17.0,
        line: 24.0,
        semibold: true,
    };
    pub const BODY: TypeToken = TypeToken {
        size: 16.0,
        line: 24.0,
        semibold: false,
    };
    pub const CAPTION: TypeToken = TypeToken {
        size: 15.0,
        line: 20.0,
        semibold: false,
    };
    pub const OVERLINE: TypeToken = TypeToken {
        size: 13.0,
        line: 16.0,
        semibold: true,
    };

    pub const TV_DISPLAY: TypeToken = TypeToken {
        size: 72.0,
        line: 76.0,
        semibold: true,
    };
    pub const TV_TITLE_L: TypeToken = TypeToken {
        size: 44.0,
        line: 50.0,
        semibold: true,
    };
    pub const TV_TITLE_M: TypeToken = TypeToken {
        size: 34.0,
        line: 40.0,
        semibold: true,
    };
    pub const TV_LABEL: TypeToken = TypeToken {
        size: 30.0,
        line: 36.0,
        semibold: true,
    };
    pub const TV_BODY: TypeToken = TypeToken {
        size: 28.0,
        line: 36.0,
        semibold: false,
    };
    pub const TV_CAPTION: TypeToken = TypeToken {
        size: 28.0,
        line: 34.0,
        semibold: false,
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tokens_are_the_palette_of_the_identity() {
        assert_eq!(vd::SURFACE_VOID, Rgba::hex(0x020307));
        assert_eq!(vd::SURFACE_BASE, Rgba::hex(0x050C16));
        assert_eq!(vd::SURFACE_RAISED, Rgba::hex(0x091727));
        assert_eq!(vd::SURFACE_OVERLAY, Rgba::hex(0x0E223B));
        assert_eq!(vd::SURFACE_HOVER, Rgba::hex(0x132F52));
        assert_eq!(vd::TEXT_PRIMARY, Rgba::hex(0xF8FAFF));
        assert_eq!(vd::TEXT_SECONDARY, Rgba::hex(0xC3D1E4));
        assert_eq!(vd::TEXT_TERTIARY, Rgba::hex(0x93A3BB));
        assert_eq!(vd::BORDER_CONTROL, Rgba::hex(0x6F8BA8));
        assert_eq!(vd::FOCUS_RING, Rgba::hex(0x9AE2FF));
        assert_eq!(vd::BORDER_ICE, Rgba { r: 0x9A, g: 0xE2, b: 0xFF, a: 0x99 });
        assert_eq!(vd::BORDER_ICE_TOP, Rgba { r: 0xF8, g: 0xFA, b: 0xFF, a: 0x40 });
        assert_eq!(
            vd::SUNSET_STOPS,
            [
                Rgba::hex(0x9AE2FF),
                Rgba::hex(0x7DC6EB),
                Rgba::hex(0x5FA9D6)
            ]
        );
        assert_eq!(vd::ON_ACCENT, Rgba::hex(0x020307));
        assert_eq!(
            [
                vd::STATUS_SUCCESS,
                vd::STATUS_INFO,
                vd::STATUS_WARNING,
                vd::STATUS_DANGER,
                vd::STATUS_EXPERIMENTAL
            ],
            [
                Rgba::hex(0x9AE2FF),
                Rgba::hex(0x5FA9D6),
                Rgba::hex(0xF2D29B),
                Rgba::hex(0xF2A0A8),
                Rgba::hex(0xCCDDF3)
            ]
        );
    }

    /// No green, mint, violet or warm accent is left: every token is blue or neutral, but the two states that warn.
    #[test]
    fn nothing_of_the_old_theme_is_left() {
        let warm = [vd::STATUS_WARNING, vd::STATUS_DANGER];
        for c in [
            vd::SURFACE_VOID,
            vd::SURFACE_BASE,
            vd::SURFACE_RAISED,
            vd::SURFACE_OVERLAY,
            vd::SURFACE_HOVER,
            vd::TEXT_PRIMARY,
            vd::TEXT_SECONDARY,
            vd::TEXT_TERTIARY,
            vd::TEXT_DISABLED,
            vd::BORDER_HAIRLINE,
            vd::BORDER_STRONG,
            vd::BORDER_CONTROL,
            vd::BORDER_CONTROL_GLASS,
            vd::FOCUS_RING,
            vd::ACCENT_SUNSET,
            vd::ACCENT_CORAL,
            vd::ACCENT_MAGENTA,
            vd::ACCENT_CYAN,
            vd::ON_ACCENT,
            vd::STATUS_SUCCESS,
            vd::STATUS_INFO,
            vd::STATUS_WARNING,
            vd::STATUS_DANGER,
            vd::STATUS_DANGER_TEXT,
            vd::STATUS_EXPERIMENTAL,
            vd::GLASS_TINT_SHEET,
            vd::GLASS_TINT_FULL,
            vd::GLASS_EDGE,
            vd::GLASS_WORST_CASE,
            vd::FOCUS_FILL,
            vd::FOCUS_GLOW,
            vd::PLAY_GLOW,
        ] {
            let cold = c.r <= c.g && c.g <= c.b;
            assert!(cold || warm.contains(&c.with_alpha(255)), "{c:?}");
        }
    }

    #[test]
    fn glass_tint_alpha_is_086() {
        assert_eq!(
            (vd::GLASS_TINT_ALPHA * 255.0).round() as u8,
            vd::GLASS_TINT_SHEET.a
        );
    }

    #[test]
    fn spring_tokens_match_report_05() {
        let table: Vec<(f64, f64)> = SPRINGS.iter().map(|s| (s.k, s.zeta)).collect();
        assert_eq!(
            table,
            vec![
                (1400.0, 1.0),
                (900.0, 0.82),
                (1000.0, 0.70),
                (380.0, 0.90),
                (520.0, 0.72),
                (260.0, 1.0),
                (170.0, 1.0)
            ]
        );
    }

    #[test]
    fn the_contrast_of_the_identity_holds() {
        let raised = vd::SURFACE_RAISED;
        assert!((contrast_ratio(vd::TEXT_PRIMARY, raised) - 17.28).abs() < 0.05);
        assert!((contrast_ratio(vd::TEXT_SECONDARY, raised) - 11.65).abs() < 0.05);
        assert!((contrast_ratio(vd::TEXT_TERTIARY, raised) - 7.04).abs() < 0.05);
        assert!((contrast_ratio(vd::TEXT_TERTIARY, vd::GLASS_WORST_CASE) - 5.73).abs() < 0.05);
        assert!(contrast_ratio(vd::TEXT_DISABLED, raised) >= 4.5);
        for stop in vd::SUNSET_STOPS {
            assert!(contrast_ratio(vd::ON_ACCENT, stop) > 6.8);
        }
        // The glass is clamped to the luminance the old theme's worst case had: the HDR behaviour is the same.
        assert!((vd::GLASS_WORST_CASE.relative_luminance() - 0.0215).abs() < 0.0005);
    }

    #[test]
    fn pack_round_trips() {
        let c = Rgba {
            r: 1,
            g: 2,
            b: 3,
            a: 4,
        };
        assert_eq!(Rgba::unpack(c.pack()), c);
        assert_eq!(c.pack(), 0x04030201);
    }
}
