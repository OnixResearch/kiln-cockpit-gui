//! Geometry, contrast, violation formatting, and deterministic PRNG utilities.

const MAX_NEAREST_TEXT_MATCHES: usize = 3;

pub(crate) fn rect_approx_eq(a: iced::Rectangle, b: iced::Rectangle) -> bool {
    (a.x - b.x).abs() < 0.75
        && (a.y - b.y).abs() < 0.75
        && (a.width - b.width).abs() < 0.75
        && (a.height - b.height).abs() < 0.75
}

pub(crate) fn rect_overlap_wh(a: iced::Rectangle, b: iced::Rectangle) -> (f32, f32) {
    let left = a.x.max(b.x);
    let right = (a.x + a.width).min(b.x + b.width);
    let top = a.y.max(b.y);
    let bottom = (a.y + a.height).min(b.y + b.height);
    ((right - left).max(0.0), (bottom - top).max(0.0))
}

pub(crate) fn rect_is_valid(r: iced::Rectangle) -> bool {
    r.x.is_finite()
        && r.y.is_finite()
        && r.width.is_finite()
        && r.height.is_finite()
        && r.width >= 0.0
        && r.height >= 0.0
}

pub(crate) fn point_inside_rect(p: iced::Point, r: iced::Rectangle, tol: f32) -> bool {
    p.x >= r.x - tol
        && p.x <= r.x + r.width + tol
        && p.y >= r.y - tol
        && p.y <= r.y + r.height + tol
}

pub(crate) fn nearest_text_for_rect(
    rect: iced::Rectangle,
    texts: &[super::model::DrawnTextSample],
) -> String {
    let mut matched: Vec<&str> = Vec::with_capacity(MAX_NEAREST_TEXT_MATCHES);
    for sample in texts {
        let (ow, oh) = rect_overlap_wh(rect, sample.bounds);
        if ow > 0.5 && oh > 0.5 {
            let trimmed = sample.content.trim();
            if !trimmed.is_empty() && matched.len() < MAX_NEAREST_TEXT_MATCHES {
                matched.push(trimmed);
                if matched.len() >= MAX_NEAREST_TEXT_MATCHES {
                    break;
                }
            }
        }
    }
    if matched.is_empty() {
        return nearest_fallback_label(rect, texts);
    }
    let joined = matched.join(" | ");
    let truncated: String = joined.chars().take(72).collect();
    format!("'{truncated}'")
}

fn nearest_fallback_label(
    rect: iced::Rectangle,
    texts: &[super::model::DrawnTextSample],
) -> String {
    let cx = rect.x + rect.width * 0.5;
    let cy = rect.y + rect.height * 0.5;
    let mut best: Option<(f32, &str)> = None;
    for sample in texts {
        let sx = sample.bounds.x + sample.bounds.width * 0.5;
        let sy = sample.bounds.y + sample.bounds.height * 0.5;
        let dist = (cx - sx).hypot(cy - sy);
        if dist < 120.0
            && best.is_none_or(|(best_d, _)| dist < best_d)
            && !sample.content.trim().is_empty()
        {
            best = Some((dist, sample.content.trim()));
        }
    }
    if let Some((_, snippet)) = best {
        return format!("near '{snippet}'");
    }
    "(no text)".to_owned()
}

pub(crate) fn relative_luminance(c: iced::Color) -> f32 {
    let lin = |v: f32| {
        if v <= 0.03928 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(c.r) + 0.7152 * lin(c.g) + 0.0722 * lin(c.b)
}

pub(crate) fn contrast_ratio(fg: iced::Color, bg: iced::Color) -> f32 {
    let l1 = relative_luminance(fg);
    let l2 = relative_luminance(bg);
    let (hi, lo) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
    (hi + 0.05) / (lo + 0.05)
}

pub(crate) fn format_violations_report(violations: &[super::model::Violation]) -> String {
    let mut unique: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    let mut lines = Vec::with_capacity(violations.len());
    for v in violations {
        let s = v.to_string();
        if unique.len() < violations.len() && unique.insert(s.clone()) {
            lines.push(s);
        }
    }
    format!(
        "UI Explorer detected {} total violations ({} unique):\n{}",
        violations.len(),
        lines.len(),
        lines.join("\n")
    )
}

#[derive(Clone, Copy)]
pub(crate) struct XorShift64(u64);

impl XorShift64 {
    pub(crate) fn new(seed: u64) -> Self {
        Self(if seed == 0 {
            0x9E37_79B9_7F4A_7C15
        } else {
            seed
        })
    }

    pub(crate) fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    pub(crate) fn pick(&mut self, len: usize) -> usize {
        if len == 0 {
            return 0;
        }
        let Ok(len_u64) = u64::try_from(len) else {
            return 0;
        };
        let Some(rem_u64) = self.next_u64().checked_rem(len_u64) else {
            return 0;
        };
        usize::try_from(rem_u64).expect("remainder fits in usize")
    }
}

pub(crate) fn layout_max_depth(root: iced::advanced::layout::Layout<'_>) -> usize {
    let mut stack = Vec::with_capacity(64);
    stack.push((root, 0usize));
    let mut best = 0usize;
    let mut visited = 0usize;
    while let Some((node, depth)) = stack.pop() {
        best = best.max(depth);
        visited += 1;
        if visited >= super::MAX_WIDGET_WALK_NODES || depth >= super::MAX_WIDGET_WALK_DEPTH {
            continue;
        }
        for child in node.children() {
            if stack.len() < super::MAX_WIDGET_WALK_NODES {
                stack.push((child, depth + 1));
            }
        }
    }
    best
}

pub(crate) fn tree_max_depth(root: &iced::advanced::widget::Tree) -> usize {
    let mut stack = Vec::with_capacity(64);
    stack.push((root, 0usize));
    let mut best = 0usize;
    let mut visited = 0usize;
    while let Some((node, depth)) = stack.pop() {
        best = best.max(depth);
        visited += 1;
        if visited >= super::MAX_WIDGET_WALK_NODES || depth >= super::MAX_WIDGET_WALK_DEPTH {
            continue;
        }
        for child in &node.children {
            if stack.len() < super::MAX_WIDGET_WALK_NODES {
                stack.push((child, depth + 1));
            }
        }
    }
    best
}
