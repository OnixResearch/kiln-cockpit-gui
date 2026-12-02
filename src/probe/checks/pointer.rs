//! Hit-testing regression for wrapped FlowRow buttons on lines 2 and 3.

struct NullClipboard;

impl iced::advanced::Clipboard for NullClipboard {
    fn read(&self, _kind: iced::advanced::clipboard::Kind) -> Option<String> {
        None
    }

    fn write(&mut self, _kind: iced::advanced::clipboard::Kind, _contents: String) {}
}

#[test]
fn flow_row_click_hit_testing_fires_messages_for_wrapped_buttons_on_lines_2_and_3()
-> Result<(), String> {
    let items: Vec<iced::Element<'_, usize>> = (0..12usize)
        .map(|idx| {
            iced::widget::button(
                iced::widget::text(format!("CHIP-{idx:02}"))
                    .size(11)
                    .wrapping(iced::widget::text::Wrapping::None),
            )
            .padding([5, 10])
            .on_press(idx)
            .into()
        })
        .collect();
    let mut flow: iced::Element<'_, usize> = crate::views::wrap_row(items)
        .spacing(6.0)
        .line_spacing(6.0)
        .into();
    let renderer = super::super::engine::ink::new_test_renderer();
    let mut tree = iced::advanced::widget::Tree::new(&flow);
    let vp = iced::Size::new(260.0, 400.0);
    let limits = iced::advanced::layout::Limits::new(iced::Size::ZERO, vp);
    let node = flow.as_widget().layout(&mut tree, &renderer, &limits);
    let layout = iced::advanced::layout::Layout::new(&node);
    let child_bounds: Vec<iced::Rectangle> = layout.children().map(|c| c.bounds()).collect();
    if child_bounds.len() != 12 {
        return Err(format!(
            "expected 12 FlowRow children, got {}",
            child_bounds.len()
        ));
    }
    let (line2_idx, line3_idx) = find_lines_2_and_3(&child_bounds)?;
    let viewport_rect = iced::Rectangle::new(iced::Point::ORIGIN, vp);
    for target_idx in [line2_idx, line3_idx] {
        let Some(rect) = child_bounds.get(target_idx).copied() else {
            return Err("missing target rect".to_owned());
        };
        dispatch_click_on_child(
            &mut flow,
            &mut tree,
            layout,
            (&renderer, viewport_rect),
            (target_idx, rect),
        )?;
    }
    Ok(())
}

fn find_lines_2_and_3(child_bounds: &[iced::Rectangle]) -> Result<(usize, usize), String> {
    let mut line_ys: Vec<f32> = Vec::with_capacity(child_bounds.len());
    for b in child_bounds {
        if !line_ys.iter().any(|&y| (y - b.y).abs() < 1.0) {
            line_ys.push(b.y);
        }
    }
    if line_ys.len() < 3 {
        return Err(format!(
            "expected FlowRow to wrap across >= 3 lines at 260px, got {} lines ({line_ys:?})",
            line_ys.len()
        ));
    }
    let line2_y = line_ys.get(1).copied().unwrap_or(0.0);
    let line3_y = line_ys.get(2).copied().unwrap_or(0.0);
    let line2_idx = child_bounds
        .iter()
        .position(|b| (b.y - line2_y).abs() < 1.0)
        .ok_or_else(|| "missing line 2 child".to_owned())?;
    let line3_idx = child_bounds
        .iter()
        .position(|b| (b.y - line3_y).abs() < 1.0)
        .ok_or_else(|| "missing line 3 child".to_owned())?;
    Ok((line2_idx, line3_idx))
}

fn dispatch_click_on_child(
    flow: &mut iced::Element<'_, usize>,
    tree: &mut iced::advanced::widget::Tree,
    layout: iced::advanced::layout::Layout<'_>,
    env: (&iced::Renderer, iced::Rectangle),
    target: (usize, iced::Rectangle),
) -> Result<(), String> {
    let (renderer, viewport_rect) = env;
    let (target_idx, rect) = target;
    let click_pt = iced::Point::new(rect.x + rect.width * 0.5, rect.y + rect.height * 0.5);
    let cursor = iced::mouse::Cursor::Available(click_pt);
    let mut published: Vec<usize> = Vec::new();
    let mut shell = iced::advanced::Shell::new(&mut published);
    let mut clipboard = NullClipboard;
    let events = [
        iced::event::Event::Mouse(iced::mouse::Event::CursorMoved { position: click_pt }),
        iced::event::Event::Mouse(iced::mouse::Event::ButtonPressed(iced::mouse::Button::Left)),
        iced::event::Event::Mouse(iced::mouse::Event::ButtonReleased(
            iced::mouse::Button::Left,
        )),
    ];
    for event in events {
        let _event_status = flow.as_widget_mut().on_event(
            tree,
            event,
            layout,
            cursor,
            renderer,
            &mut clipboard,
            &mut shell,
            &viewport_rect,
        );
    }
    if published != vec![target_idx] {
        return Err(format!(
            "clicking FlowRow child #{target_idx} at {click_pt:?} (bounds={rect:?}) published {published:?}, expected [{target_idx}]"
        ));
    }
    Ok(())
}
