//! Unit tests for WCAG contrast and square geometry invariants.

fn relative_luminance(c: iced::Color) -> f32 {
    fn channel(v: f32) -> f32 {
        if v <= 0.03928 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    }
    0.2126 * channel(c.r) + 0.7152 * channel(c.g) + 0.0722 * channel(c.b)
}

fn contrast_ratio(a: iced::Color, b: iced::Color) -> f32 {
    let l1 = relative_luminance(a);
    let l2 = relative_luminance(b);
    let (hi, lo) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
    (hi + 0.05) / (lo + 0.05)
}

#[test]
fn identity_palettes_meet_wcag_aa_contrast_and_square_geometry() {
    for p in [
        super::tokens::KilnPalette::light(),
        super::tokens::KilnPalette::dark(),
    ] {
        assert!(contrast_ratio(p.foreground, p.secondary) >= 12.0);
        assert!(contrast_ratio(p.muted_foreground, p.secondary) >= 4.5);
        assert!(contrast_ratio(p.primary_foreground, p.primary) >= 12.0);
        for tone in [
            kiln_ui_core::identity::SignalTone::Success,
            kiln_ui_core::identity::SignalTone::Danger,
            kiln_ui_core::identity::SignalTone::Info,
            kiln_ui_core::identity::SignalTone::Warning,
            kiln_ui_core::identity::SignalTone::Queued,
        ] {
            let (fg, bg) = p.signal(tone);
            assert!(
                contrast_ratio(fg, bg) >= 4.5,
                "tone {tone:?} failed 4.5:1 contrast in dark={}",
                p.dark
            );
            // NASA identity red is never used as a status tone.
            assert_ne!(fg, super::tokens::BRAND_RED);
            assert_ne!(bg, super::tokens::BRAND_RED);
        }
    }
    // Square geometry helper stays strictly 0; rounded helper applies the requested radius.
    let border = super::tokens::square_border(super::tokens::BRAND_RED, 1.0);
    assert_eq!(border.radius, iced::border::Radius::from(0.0));
    let panel_border = super::tokens::rounded_border(
        super::tokens::KilnPalette::dark().border,
        1.0,
        super::tokens::PANEL_RADIUS,
    );
    assert_eq!(
        panel_border.radius,
        iced::border::Radius::from(super::tokens::PANEL_RADIUS)
    );
    assert_eq!(
        super::tokens::KilnPalette::dark().background,
        super::tokens::hex(0x0B0E14)
    );
    assert_eq!(
        super::tokens::KilnPalette::light().background,
        super::tokens::hex(0xF6F8FB)
    );
    assert_eq!(super::tokens::BRAND_ORANGE, super::tokens::hex(0xF97316));
}
