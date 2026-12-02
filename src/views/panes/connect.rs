//! Per-user Herdr Core (`hc`) connection selector bar and registration form.

impl crate::shell::CockpitApp {
    pub(super) fn view_hc_connection_bar(
        &self,
        p: crate::theme::KilnPalette,
    ) -> iced::Element<'_, crate::shell::Message> {
        let auth = self.caller_auth_context();
        let connections = crate::core::effective_hc_connections(&self.snapshot.hc_connections);
        let conn_items = self.build_hc_connection_chips(p, &connections);

        let can_open_register = self.hc_show_register_form
            || (auth.is_connected()
                && auth.permits_action(crate::core::ApiTokenAction::ManageClaims));
        let chip_header = iced::widget::row![
            iced::widget::text("HC CONNECTION")
                .font(crate::views::FONT_MONO_BOLD)
                .size(11)
                .color(p.muted_foreground)
                .wrapping(iced::widget::text::Wrapping::None),
            iced::widget::horizontal_space(),
            iced::widget::button(
                iced::widget::text(if self.hc_show_register_form {
                    "CLOSE FORM"
                } else {
                    "+ CONNECT HC"
                })
                .font(crate::views::FONT_MONO_BOLD)
                .size(11)
                .wrapping(iced::widget::text::Wrapping::None),
            )
            .style(crate::theme::action_button_style(
                p,
                self.hc_show_register_form,
            ))
            .padding([5, 10])
            .on_press_maybe(
                can_open_register.then_some(crate::shell::Message::ToggleHcRegisterForm),
            ),
        ]
        .spacing(8)
        .align_y(iced::Alignment::Center)
        .width(iced::Length::Fill);

        let mut bar_col = iced::widget::column![
            chip_header,
            crate::views::wrap_row(conn_items)
                .spacing(6.0)
                .line_spacing(6.0),
        ]
        .spacing(8);

        if let Some(detail_line) = self.format_active_hc_profile(&connections) {
            bar_col = bar_col.push(
                iced::widget::text(detail_line)
                    .font(crate::views::FONT_MONO)
                    .size(10)
                    .color(p.muted_foreground),
            );
        }

        if self.hc_show_register_form {
            bar_col = bar_col
                .push(iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)))
                .push(self.view_hc_register_form(p));
        }

        iced::widget::container(bar_col)
            .padding([10, 14])
            .width(iced::Length::Fill)
            .style(crate::theme::framed_panel_style(p))
            .into()
    }

    fn build_hc_connection_chips(
        &self,
        p: crate::theme::KilnPalette,
        connections: &[kiln_fleet_core::wire_types::HcConnectionProfileDto],
    ) -> Vec<iced::Element<'_, crate::shell::Message>> {
        let mut conn_items: Vec<iced::Element<'_, crate::shell::Message>> =
            Vec::with_capacity(connections.len());
        for conn in connections {
            let is_active = conn.id.eq_ignore_ascii_case(&self.active_hc_connection);
            let chip_label = crate::core::format_hc_connection_chip_label(conn);
            let chip_btn = iced::widget::button(
                iced::widget::text(chip_label)
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(11)
                    .wrapping(iced::widget::text::Wrapping::None),
            )
            .style(crate::theme::action_button_style(p, is_active))
            .padding([5, 10])
            .on_press(crate::shell::Message::SelectHcConnection(conn.id.clone()));

            if crate::core::is_removable_hc_connection(conn) {
                let can_remove = self.prove_hc_remove(&conn.id, &conn.label).is_ok();
                conn_items.push(
                    iced::widget::row![
                        chip_btn,
                        iced::widget::button(
                            iced::widget::text("REMOVE")
                                .font(crate::views::FONT_MONO_BOLD)
                                .size(10)
                                .wrapping(iced::widget::text::Wrapping::None),
                        )
                        .style(crate::theme::danger_button_style(p))
                        .padding([5, 7])
                        .on_press_maybe(can_remove.then_some(
                            crate::shell::Message::RequestRemoveHcConnection(
                                conn.id.clone(),
                                conn.label.clone(),
                            ),
                        )),
                    ]
                    .spacing(3)
                    .align_y(iced::Alignment::Center)
                    .into(),
                );
            } else {
                conn_items.push(chip_btn.into());
            }
        }
        conn_items
    }

    fn format_active_hc_profile(
        &self,
        connections: &[kiln_fleet_core::wire_types::HcConnectionProfileDto],
    ) -> Option<String> {
        let active_prof =
            crate::core::find_hc_connection_profile(&self.active_hc_connection, connections)?;
        if active_prof
            .id
            .eq_ignore_ascii_case(crate::core::HC_ALL_CONNECTION_ID)
        {
            return None;
        }
        let mut details = vec![
            format!("ID: {}", active_prof.id),
            format!("OWNER: @{}", active_prof.owner),
            format!("SOURCE: {}", active_prof.source.to_uppercase()),
        ];
        if let Some(sock) = active_prof.socket_path.as_deref() {
            details.push(format!("HERDR_SOCKET={sock}"));
        }
        if let Some(hm) = active_prof.herdr_machine.as_deref() {
            details.push(format!("HERDR={hm}"));
        }
        if let Some(m) = active_prof.machine.as_deref() {
            details.push(format!("HOST={m}"));
        }
        Some(details.join("  ·  "))
    }

    fn view_hc_register_form(
        &self,
        p: crate::theme::KilnPalette,
    ) -> iced::Element<'_, crate::shell::Message> {
        let can_register = self.prove_hc_register_form().is_ok();
        let top_row = self.view_hc_register_top_inputs(p, can_register);
        let bottom_row = self.view_hc_register_bottom_row(p, can_register);

        iced::widget::container(
            iced::widget::column![
                iced::widget::row![
                    iced::widget::text("CONNECT PER-USER HC")
                        .font(crate::views::FONT_MONO_BOLD)
                        .size(11)
                        .color(p.foreground),
                    iced::widget::horizontal_space(),
                    iced::widget::text("POST /v1/hc/connections/register")
                        .font(crate::views::FONT_MONO)
                        .size(10)
                        .color(p.muted_foreground),
                ]
                .align_y(iced::Alignment::Center),
                top_row,
                bottom_row,
            ]
            .spacing(8),
        )
        .padding([10, 12])
        .width(iced::Length::Fill)
        .style(crate::theme::table_head_style(p))
        .into()
    }

    fn hc_register_field<'a>(
        p: crate::theme::KilnPalette,
        placeholder: &'static str,
        val: &'a str,
        portion_and_submit: (u16, bool),
        on_input: fn(String) -> crate::shell::Message,
    ) -> iced::Element<'a, crate::shell::Message> {
        let (portion, can_register) = portion_and_submit;
        let base = iced::widget::text_input(placeholder, val)
            .style(crate::theme::input_style(p))
            .on_input(on_input)
            .width(iced::Length::FillPortion(portion))
            .padding([6, 10])
            .size(12);
        if can_register {
            base.on_submit(crate::shell::Message::SubmitHcRegister)
                .into()
        } else {
            base.into()
        }
    }

    fn view_hc_register_top_inputs(
        &self,
        p: crate::theme::KilnPalette,
        can_register: bool,
    ) -> iced::Element<'_, crate::shell::Message> {
        let form = &self.hc_register_form;
        iced::widget::row![
            Self::hc_register_field(
                p,
                "Label (required, e.g. alice-local)",
                &form.label,
                (2, can_register),
                crate::shell::Message::HcRegisterLabelChanged,
            ),
            Self::hc_register_field(
                p,
                "Local socket_path (optional, e.g. /run/user/1001/herdr-core/daemon.sock)",
                &form.socket_path,
                (3, can_register),
                crate::shell::Message::HcRegisterSocketChanged,
            ),
        ]
        .spacing(8)
        .align_y(iced::Alignment::Center)
        .into()
    }

    fn view_hc_register_bottom_row(
        &self,
        p: crate::theme::KilnPalette,
        can_register: bool,
    ) -> iced::Element<'_, crate::shell::Message> {
        let form = &self.hc_register_form;
        iced::widget::row![
            Self::hc_register_field(
                p,
                "herdr_machine alias (optional)",
                &form.herdr_machine,
                (2, can_register),
                crate::shell::Message::HcRegisterHerdrMachineChanged,
            ),
            Self::hc_register_field(
                p,
                "Fleet machine (optional, e.g. aspen3)",
                &form.machine,
                (2, can_register),
                crate::shell::Message::HcRegisterMachineChanged,
            ),
            iced::widget::button(
                iced::widget::text("REGISTER")
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(11)
                    .wrapping(iced::widget::text::Wrapping::None),
            )
            .style(crate::theme::primary_button_style(p))
            .padding([6, 12])
            .on_press_maybe(can_register.then_some(crate::shell::Message::SubmitHcRegister)),
            iced::widget::button(
                iced::widget::text("CANCEL")
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(11)
                    .wrapping(iced::widget::text::Wrapping::None),
            )
            .style(crate::theme::secondary_button_style(p))
            .padding([6, 10])
            .on_press(crate::shell::Message::ToggleHcRegisterForm),
        ]
        .spacing(8)
        .align_y(iced::Alignment::Center)
        .into()
    }
}
