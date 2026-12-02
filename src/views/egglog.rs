//! Optional Egglog formal proof runner module (disabled by default).

use iced::widget::{
    button, column, container, horizontal_rule, horizontal_space, row, scrollable, text,
    text_editor,
};
use iced::{Alignment, Element, Length};

use crate::core::{SAMPLE_EGGLOG_MERGE, SAMPLE_EGGLOG_WORKFLOW, classify_egglog_output};
use crate::theme::{self, EDITOR_FG, EDITOR_MUTED, KilnPalette};
use crate::views::{FONT_MONO, FONT_MONO_BOLD, chip_strip, panel_header, signal_badge};
use crate::{CockpitApp, Message};

impl CockpitApp {
    pub(crate) fn view_egglog(&self, p: KilnPalette) -> Element<'_, Message> {
        let controls = chip_strip(
            p,
            row![
                button(
                    text("RUN REMOTE PROOF")
                        .font(FONT_MONO_BOLD)
                        .size(11)
                        .wrapping(text::Wrapping::None),
                )
                .style(theme::primary_button_style(p))
                .padding([7, 14])
                .on_press(Message::RunEgglogRemote),
                button(
                    text("OFFLINE CHECK")
                        .font(FONT_MONO_BOLD)
                        .size(11)
                        .wrapping(text::Wrapping::None),
                )
                .style(theme::secondary_button_style(p))
                .padding([7, 12])
                .on_press(Message::RunEgglogOffline),
                button(
                    text("WORKFLOW SAMPLE")
                        .font(FONT_MONO)
                        .size(10)
                        .wrapping(text::Wrapping::None),
                )
                .style(theme::ghost_button_style(p))
                .padding([6, 10])
                .on_press(Message::LoadEgglogSample(SAMPLE_EGGLOG_WORKFLOW)),
                button(
                    text("MERGE SAMPLE")
                        .font(FONT_MONO)
                        .size(10)
                        .wrapping(text::Wrapping::None),
                )
                .style(theme::ghost_button_style(p))
                .padding([6, 10])
                .on_press(Message::LoadEgglogSample(SAMPLE_EGGLOG_MERGE)),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        );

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

        let runner_panel = container(column![
            panel_header(
                p,
                "EGGLOG FORMAL PROOF RUNNER",
                "OPTIONAL MODULE · WORKFLOW EQUIVALENCE & 4-VERSION MERGE",
            ),
            horizontal_rule(1).style(theme::hairline_rule_style(p)),
            container(column![controls, editor_widget].spacing(10)).padding(14),
        ])
        .width(Length::Fill)
        .style(theme::framed_panel_style(p));

        let mut col = column![runner_panel].spacing(12);

        if let Some(out) = &self.egglog_output {
            let (tone, badge_label) = classify_egglog_output(out);
            col = col.push(
                container(
                    column![
                        row![
                            text("PROOF RECEIPT")
                                .font(FONT_MONO_BOLD)
                                .size(11)
                                .color(EDITOR_MUTED),
                            signal_badge(p, tone, badge_label.to_owned()),
                            horizontal_space(),
                            button(text("CLEAR").font(FONT_MONO_BOLD).size(10))
                                .style(theme::sidebar_control_button_style())
                                .padding([3, 8])
                                .on_press(Message::ClearEgglogOutput),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                        horizontal_rule(1).style(theme::sidebar_rule_style()),
                        scrollable(text(out).font(FONT_MONO).size(11).color(EDITOR_FG))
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
