//! Geometry tokens, WCAG ink selection, and semantic colors for blueprint nodes and ports.

pub(super) const PORT_SOCKET_RADIUS: f32 = 5.5;
pub(super) const PORT_HIT_RADIUS_WORLD: f32 = 13.0;
pub(super) const GRID_PITCH_WORLD: f32 = 32.0;

pub const DEFAULT_FIT_WIDTH: f32 = 820.0;
pub const DEFAULT_FIT_HEIGHT: f32 = 520.0;

pub(super) fn port_type_color(type_tag: &str, p: crate::theme::KilnPalette) -> iced::Color {
    match type_tag {
        "event" | "rationale" => p.warning,
        "artifact" | "spec" => p.info,
        "gate" | "evidence" => p.success,
        "dep" | "task" => {
            if p.dark {
                crate::theme::hex(0x9BA3B0)
            } else {
                crate::theme::hex(0x525866)
            }
        }
        _ => p.primary,
    }
}

/// Pick high-contrast ink (`#0B0B0B` or `#FFFFFF`) against an arbitrary badge fill color
/// using WCAG 2.x relative luminance so dark-mode pastel accents remain razor-sharp.
pub fn contrasting_ink(bg: iced::Color) -> iced::Color {
    let lin = |v: f32| {
        if v <= 0.03928 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    let lum = 0.2126 * lin(bg.r) + 0.7152 * lin(bg.g) + 0.0722 * lin(bg.b);
    if lum > 0.179 {
        crate::theme::hex(0x0B0B0B)
    } else {
        iced::Color::WHITE
    }
}

pub(super) fn kind_accent_color(
    kind: crate::blueprint::EditorNodeKind,
    p: crate::theme::KilnPalette,
) -> iced::Color {
    match kind {
        crate::blueprint::EditorNodeKind::Lattice(crate::blueprint::LatticeNodeKind::Trigger)
        | crate::blueprint::EditorNodeKind::Cairn(crate::blueprint::CairnNodeKind::Proposal) => {
            p.warning
        }
        crate::blueprint::EditorNodeKind::Lattice(
            crate::blueprint::LatticeNodeKind::Build | crate::blueprint::LatticeNodeKind::Artifact,
        )
        | crate::blueprint::EditorNodeKind::Cairn(
            crate::blueprint::CairnNodeKind::Design | crate::blueprint::CairnNodeKind::SpecReq,
        ) => p.info,
        crate::blueprint::EditorNodeKind::Lattice(
            crate::blueprint::LatticeNodeKind::Test | crate::blueprint::LatticeNodeKind::Gate,
        )
        | crate::blueprint::EditorNodeKind::Cairn(
            crate::blueprint::CairnNodeKind::VerifyGate | crate::blueprint::CairnNodeKind::Evidence,
        ) => p.success,
        crate::blueprint::EditorNodeKind::Lattice(crate::blueprint::LatticeNodeKind::Deploy) => {
            crate::theme::BRAND_RED
        }
        crate::blueprint::EditorNodeKind::Lattice(crate::blueprint::LatticeNodeKind::Hook)
        | crate::blueprint::EditorNodeKind::Cairn(crate::blueprint::CairnNodeKind::Task) => {
            if p.dark {
                crate::theme::hex(0x5A6372)
            } else {
                crate::theme::hex(0x2F3540)
            }
        }
    }
}

pub(super) fn short_type_tag(tag: &str) -> &str {
    match tag {
        "event" => "evt",
        "artifact" => "art",
        "gate" => "gat",
        "dep" => "dep",
        "rationale" => "rat",
        "spec" => "spc",
        "task" => "tsk",
        "evidence" => "evd",
        other => other,
    }
}

pub(crate) fn clip_text(raw: &str, max_chars: usize) -> String {
    let clean = raw.lines().next().unwrap_or("").trim();
    if clean.chars().count() <= max_chars {
        return clean.to_owned();
    }
    let mut out: String = clean.chars().take(max_chars.saturating_sub(1)).collect();
    out.push('…');
    out
}
