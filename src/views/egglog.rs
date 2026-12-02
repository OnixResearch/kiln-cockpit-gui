//! Optional Egglog formal proof runner module (disabled by default).

use iced::widget::{
    button, column, container, horizontal_rule, horizontal_space, row, scrollable, text,
    text_editor,
};
use iced::{Alignment, Element, Length};

use crate::core::{
    DEFAULT_REMOTE_URL, SAMPLE_EGGLOG_MERGE, SAMPLE_EGGLOG_WORKFLOW, api_prefix,
    classify_egglog_output,
};
use crate::theme::{self, EDITOR_FG, EDITOR_MUTED, KilnPalette, SignalTone};
use crate::views::{FONT_MONO, FONT_MONO_BOLD, panel_header, signal_badge, wrap_row};
use crate::{CockpitApp, Message};

impl CockpitApp {
    pub(crate) fn view_egglog(&self, p: KilnPalette) -> Element<'_, Message> {
        let is_local_fleet = api_prefix(&self.url) == "/v1";
        let remote_label = if self.egglog_inflight {
            "VERIFYING…"
        } else if is_local_fleet {
            "RUN REMOTE PROOF (REMOTE ONLY)"
        } else {
            "RUN REMOTE PROOF"
        };

        let can_run_remote = self.prove_egglog_remote_action().is_ok();
        let remote_btn = button(
            text(remote_label)
                .font(FONT_MONO_BOLD)
                .size(11)
                .wrapping(text::Wrapping::None),
        )
        .padding([7, 14])
        .on_press_maybe(can_run_remote.then_some(Message::RunEgglogRemote));
        let remote_btn: Element<'_, Message> = if is_local_fleet {
            remote_btn.style(theme::secondary_button_style(p)).into()
        } else {
            remote_btn.style(theme::primary_button_style(p)).into()
        };

        let offline_btn = button(
            text("OFFLINE CHECK")
                .font(FONT_MONO_BOLD)
                .size(11)
                .wrapping(text::Wrapping::None),
        )
        .padding([7, 12])
        .on_press(Message::RunEgglogOffline);
        let offline_btn: Element<'_, Message> = if is_local_fleet {
            offline_btn.style(theme::primary_button_style(p)).into()
        } else {
            offline_btn.style(theme::secondary_button_style(p)).into()
        };

        let mut control_items: Vec<Element<'_, Message>> = vec![
            remote_btn,
            offline_btn,
            button(
                text("WORKFLOW SAMPLE")
                    .font(FONT_MONO)
                    .size(10)
                    .wrapping(text::Wrapping::None),
            )
            .style(theme::ghost_button_style(p))
            .padding([6, 10])
            .on_press(Message::LoadEgglogSample(SAMPLE_EGGLOG_WORKFLOW))
            .into(),
            button(
                text("MERGE SAMPLE")
                    .font(FONT_MONO)
                    .size(10)
                    .wrapping(text::Wrapping::None),
            )
            .style(theme::ghost_button_style(p))
            .padding([6, 10])
            .on_press(Message::LoadEgglogSample(SAMPLE_EGGLOG_MERGE))
            .into(),
        ];

        if is_local_fleet {
            control_items.push(
                button(
                    text("SWITCH -> REMOTE")
                        .font(FONT_MONO_BOLD)
                        .size(10)
                        .wrapping(text::Wrapping::None),
                )
                .style(theme::action_button_style(p, false))
                .padding([6, 10])
                .on_press(Message::SwitchEndpoint(DEFAULT_REMOTE_URL.to_owned()))
                .into(),
            );
            control_items.push(signal_badge(
                p,
                SignalTone::Warning,
                "REMOTE ONLY".to_owned(),
            ));
        }

        let controls = wrap_row(control_items).spacing(8.0).line_spacing(6.0);

        let editor_widget: Element<'_, Message> = match &self.egglog_editor {
            Some(content) => text_editor(content)
                .on_action(Message::EgglogEdited)
                .style(theme::editor_style())
                .font(FONT_MONO)
                .height(Length::Fixed(230.0))
                .into(),
            None => container(
                text(
                    "Egglog editor buffer is lazily allocated when this optional module is active.",
                )
                .font(FONT_MONO)
                .size(11)
                .color(EDITOR_MUTED),
            )
            .padding(14)
            .width(Length::Fill)
            .style(theme::terminal_panel_style())
            .into(),
        };

        let mut runner_body = column![controls].spacing(10);
        if is_local_fleet {
            runner_body = runner_body.push(
                text("Local kiln-fleet (127.0.0.1:8095) does not serve /api/verify/egglog. Use OFFLINE CHECK locally or SWITCH -> REMOTE (kiln.blr.dev) for remote proof.")
                    .font(FONT_MONO)
                    .size(11)
                    .color(p.muted_foreground)
                    .wrapping(text::Wrapping::WordOrGlyph)
                    .width(Length::Fill),
            );
        }
        runner_body = runner_body.push(editor_widget);

        let runner_panel = container(column![
            panel_header(
                p,
                "EGGLOG FORMAL PROOF RUNNER",
                "OPTIONAL MODULE · WORKFLOW EQUIVALENCE & 4-VERSION MERGE",
            ),
            horizontal_rule(1).style(theme::hairline_rule_style(p)),
            container(runner_body).padding(14),
        ])
        .width(Length::Fill)
        .style(theme::framed_panel_style(p));

        let mut col = column![runner_panel].spacing(12);

        if let Some(out) = &self.egglog_output {
            let (tone, badge_label) = classify_egglog_output(out);
            let dark_p = KilnPalette::dark();
            col = col.push(
                container(
                    column![
                        row![
                            text("PROOF RECEIPT")
                                .font(FONT_MONO_BOLD)
                                .size(11)
                                .color(EDITOR_MUTED),
                            signal_badge(dark_p, tone, badge_label.to_owned()),
                            horizontal_space(),
                            button(text("CLEAR").font(FONT_MONO_BOLD).size(10))
                                .style(theme::sidebar_control_button_style())
                                .padding([3, 8])
                                .on_press(Message::ClearEgglogOutput),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                        horizontal_rule(1).style(theme::sidebar_rule_style()),
                        scrollable(
                            container(
                                text(out)
                                    .font(FONT_MONO)
                                    .size(11)
                                    .color(EDITOR_FG)
                                    .wrapping(text::Wrapping::WordOrGlyph)
                                    .width(Length::Fill),
                            )
                            .padding(iced::Padding {
                                top: 0.0,
                                right: 10.0,
                                bottom: 0.0,
                                left: 0.0,
                            })
                            .width(Length::Fill),
                        )
                        .direction(iced::widget::scrollable::Direction::Vertical(
                            iced::widget::scrollable::Scrollbar::new()
                                .width(4)
                                .scroller_width(4)
                                .spacing(2),
                        ))
                        .style(theme::sidebar_scrollable_style())
                        .width(Length::Fill)
                        .height(Length::Fixed(220.0)),
                    ]
                    .spacing(8),
                )
                .padding(14)
                .width(Length::Fill)
                .style(theme::terminal_panel_style()),
            );
        }

        col.into()
    }
}
