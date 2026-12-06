//! Left navigation rail: brand mark, collapse toggle, numbered module list, and urgency pips.

const EXPANDED_WIDTH: f32 = 208.0;
const COMPACT_WIDTH: f32 = 56.0;

/// Rail presentation derived from `HudState::rail_compact`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum NavDensity {
    Expanded,
    Compact,
}

impl NavDensity {
    const fn width(self) -> f32 {
        match self {
            Self::Expanded => EXPANDED_WIDTH,
            Self::Compact => COMPACT_WIDTH,
        }
    }
}

fn active_indicator_style(is_active: bool) -> iced::widget::container::Style {
    let fill = if is_active {
        crate::theme::BRAND_ORANGE
    } else {
        iced::Color::TRANSPARENT
    };
    crate::theme::container_style(
        Some(iced::Background::Color(fill)),
        None,
        crate::theme::rounded_border(fill, 0.0, 2.0),
        crate::theme::no_shadow(),
    )
}

fn nav_ink(is_active: bool) -> iced::Color {
    if is_active {
        crate::theme::SIDEBAR_FG
    } else {
        crate::theme::SIDEBAR_MUTED
    }
}

impl crate::shell::CockpitApp {
    pub(crate) fn render_sidebar(
        &self,
        p: crate::theme::KilnPalette,
    ) -> iced::Element<'_, crate::shell::Message> {
        let mode = if self.hud.rail_compact {
            NavDensity::Compact
        } else {
            NavDensity::Expanded
        };
        let live_active = super::strip::live_active_pane_count(
            &self.snapshot.attempts,
            &self.snapshot.panes,
            &self.snapshot.pane_meta,
        );
        let nav = self.render_sidebar_nav(p, mode, live_active);
        let bar_width = if mode == NavDensity::Compact { 2 } else { 4 };
        let nav_scroll = iced::widget::scrollable(nav.width(iced::Length::Fill))
            .direction(iced::widget::scrollable::Direction::Vertical(
                iced::widget::scrollable::Scrollbar::new()
                    .width(bar_width)
                    .scroller_width(bar_width)
                    .spacing(2),
            ))
            .style(crate::theme::sidebar_scrollable_style())
            .width(iced::Length::Fill)
            .height(iced::Length::Fill);

        let body = iced::widget::column![
            self.render_rail_brand(mode, live_active),
            iced::widget::horizontal_rule(1).style(crate::theme::sidebar_rule_style()),
            nav_scroll,
            iced::widget::horizontal_rule(1).style(crate::theme::sidebar_rule_style()),
            self.render_sidebar_controls(p),
        ]
        .spacing(12)
        .padding(match mode {
            NavDensity::Expanded => [16, 12],
            NavDensity::Compact => [16, 6],
        })
        .width(iced::Length::Fixed(mode.width()))
        .height(iced::Length::Fill);

        iced::widget::container(body)
            .width(iced::Length::Fixed(mode.width()))
            .height(iced::Length::Fill)
            .style(crate::theme::sidebar_style())
            .into()
    }

    fn render_rail_brand(
        &self,
        mode: NavDensity,
        active_attempts: usize,
    ) -> iced::Element<'_, crate::shell::Message> {
        let is_firing =
            active_attempts > 0 || self.snapshot.dispatch_state.eq_ignore_ascii_case("running");
        let toggle = iced::widget::button(
            iced::widget::text(match mode {
                NavDensity::Expanded => "«",
                NavDensity::Compact => "»",
            })
            .font(crate::views::FONT_MONO_BOLD)
            .size(11)
            .wrapping(iced::widget::text::Wrapping::None),
        )
        .style(crate::theme::sidebar_control_button_style())
        .padding([2, 6])
        .on_press(crate::shell::Message::Ui(crate::shell::UiMsg::ToggleRail));

        match mode {
            NavDensity::Compact => iced::widget::column![
                crate::theme::brand_mark(is_firing, 28.0),
                toggle
            ]
            .spacing(8)
            .align_x(iced::Alignment::Center)
            .width(iced::Length::Fill)
            .into(),
            NavDensity::Expanded => iced::widget::row![
                crate::theme::brand_mark(is_firing, 32.0),
                iced::widget::column![
                    iced::widget::text("KILN")
                        .font(crate::views::FONT_MONO_BOLD)
                        .size(16)
                        .color(crate::theme::SIDEBAR_FG),
                    iced::widget::text("STEERING COCKPIT")
                        .font(crate::views::FONT_MONO)
                        .size(9)
                        .color(crate::theme::SIDEBAR_MUTED)
                        .wrapping(iced::widget::text::Wrapping::None),
                ]
                .spacing(1),
                iced::widget::horizontal_space(),
                toggle,
            ]
            .spacing(10)
            .align_y(iced::Alignment::Center)
            .into(),
        }
    }

    fn render_sidebar_nav(
        &self,
        p: crate::theme::KilnPalette,
        mode: NavDensity,
        live_active: usize,
    ) -> iced::widget::Column<'_, crate::shell::Message> {
        let mut nav = iced::widget::column![].spacing(4);
        if mode == NavDensity::Expanded {
            nav = nav.push(
                iced::widget::text("VIEWS")
                    .font(crate::views::FONT_MONO)
                    .size(10)
                    .color(crate::theme::SIDEBAR_MUTED),
            );
        }
        for (idx, &tab) in self.modules.enabled_tabs().iter().enumerate() {
            let pip = self.nav_pip(p, tab);
            let count = self.sidebar_tab_count(tab, live_active);
            let count_accent = (tab == crate::core::CockpitTab::Panes && live_active > 0)
                .then_some(crate::theme::KilnPalette::dark().info);
            nav = nav.push(self.render_sidebar_nav_item(idx, tab, mode, count, count_accent, pip));
        }
        nav
    }

    fn render_sidebar_nav_item(
        &self,
        idx: usize,
        tab: crate::core::CockpitTab,
        mode: NavDensity,
        count: String,
        count_accent: Option<iced::Color>,
        pip: Option<iced::Color>,
    ) -> iced::Element<'_, crate::shell::Message> {
        let is_active = self.tab == tab;
        let indicator = iced::widget::container(iced::widget::Space::new(
            iced::Length::Fixed(3.0),
            iced::Length::Fixed(22.0),
        ))
        .style(move |_theme: &iced::Theme| active_indicator_style(is_active));
        let (content, padding) = match mode {
            NavDensity::Compact => (compact_item(tab, count, count_accent, pip, is_active), [6, 2]),
            NavDensity::Expanded => {
                let label = crate::core::module_spec(tab).label.to_uppercase();
                (expanded_item(idx, label, count, count_accent, pip, is_active), [7, 8])
            }
        };
        let item_btn = iced::widget::button(content)
            .style(crate::theme::sidebar_nav_button_style(is_active))
            .padding(padding)
            .width(iced::Length::Fill)
            .on_press(crate::shell::Message::SelectTab(tab));

        iced::widget::row![indicator, item_btn]
            .spacing(4)
            .align_y(iced::Alignment::Center)
            .into()
    }
}

fn nav_label<'a>(
    value: String,
    size: u16,
    is_bold: bool,
    color: iced::Color,
) -> iced::widget::Text<'a> {
    iced::widget::text(value)
        .font(if is_bold {
            crate::views::FONT_MONO_BOLD
        } else {
            crate::views::FONT_MONO
        })
        .size(size)
        .color(color)
        .wrapping(iced::widget::text::Wrapping::None)
}

fn nav_index<'a>(idx: usize, is_active: bool) -> iced::widget::Text<'a> {
    let color = if is_active {
        crate::theme::BRAND_ORANGE
    } else {
        crate::theme::SIDEBAR_MUTED
    };
    nav_label(format!("{:02}", idx + 1), 11, is_active, color)
}

const fn compact_code(tab: crate::core::CockpitTab) -> &'static str {
    match tab {
        crate::core::CockpitTab::Factory => "CMD",
        crate::core::CockpitTab::Machines => "MCH",
        crate::core::CockpitTab::Inbox => "INB",
        crate::core::CockpitTab::Claims => "CLM",
        crate::core::CockpitTab::Work => "WRK",
        crate::core::CockpitTab::MergeQueue => "MRG",
        crate::core::CockpitTab::Panes => "PNE",
        crate::core::CockpitTab::Cairn => "CRN",
        crate::core::CockpitTab::Editor => "EDT",
        crate::core::CockpitTab::Egglog => "EGG",
    }
}

/// Compact rail cell: centered 3-letter view code over a tiny count badge (plus urgency pip).
fn compact_item<'a>(
    tab: crate::core::CockpitTab,
    count: String,
    count_accent: Option<iced::Color>,
    pip: Option<iced::Color>,
    is_active: bool,
) -> iced::Element<'a, crate::shell::Message> {
    let code_color = if is_active {
        crate::theme::BRAND_ORANGE
    } else {
        crate::theme::SIDEBAR_FG
    };
    let count_color = count_accent.unwrap_or_else(|| nav_ink(is_active));
    let badge = iced::widget::row![nav_label(count, 8, count_accent.is_some(), count_color)]
        .push_maybe(pip.map(|color| crate::theme::status_dot(color, 5.0)))
        .spacing(3)
        .align_y(iced::Alignment::Center);
    iced::widget::column![
        nav_label(compact_code(tab).to_owned(), 10, is_active, code_color),
        badge,
    ]
    .spacing(2)
    .align_x(iced::Alignment::Center)
    .width(iced::Length::Fill)
    .into()
}

/// Expanded rail row: `01  LABEL  [pip] count`.
fn expanded_item<'a>(
    idx: usize,
    label: String,
    count: String,
    count_accent: Option<iced::Color>,
    pip: Option<iced::Color>,
    is_active: bool,
) -> iced::Element<'a, crate::shell::Message> {
    let color = nav_ink(is_active);
    let count_color = count_accent.unwrap_or(color);
    iced::widget::row![
        nav_index(idx, is_active),
        nav_label(label, 11, is_active, color).width(iced::Length::Fill),
    ]
    .push_maybe(pip.map(|color| crate::theme::status_dot(color, 6.0)))
    .push(nav_label(count, 11, count_accent.is_some(), count_color))
    .spacing(6)
    .align_y(iced::Alignment::Center)
    .width(iced::Length::Fill)
    .into()
}
