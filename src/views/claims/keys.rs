//! Scoped API tokens panel rendered beneath active fleet claims.

impl crate::shell::CockpitApp {
    pub(super) fn view_api_tokens_panel(
        &self,
        p: crate::theme::KilnPalette,
    ) -> iced::Element<'_, crate::shell::Message> {
        let mut rows = iced::widget::column![
            crate::views::panel_header(
                p,
                "SCOPED API TOKENS",
                "GET /V1/TOKENS · REVOCABLE · SECRETS REDACTED",
            ),
            iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)),
        ];

        let mut count = 0usize;
        for tok in &self.snapshot.tokens {
            let is_repo_match = tok
                .allowed_repos
                .iter()
                .any(|repo| crate::core::matches_filter(&self.filter, repo));
            if !crate::core::matches_filter(&self.filter, &tok.token_id)
                && !crate::core::matches_filter(&self.filter, &tok.label)
                && !crate::core::matches_filter(&self.filter, &tok.owner)
                && !crate::core::matches_filter(&self.filter, &tok.role)
                && !is_repo_match
            {
                continue;
            }
            if count > 0 {
                rows = rows.push(
                    iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)),
                );
            }
            count += 1;
            rows = rows.push(self.view_api_token_row(p, tok));
        }

        if count == 0 {
            rows = rows.push(
                iced::widget::container(
                    iced::widget::text(
                        "No matching API tokens (or endpoint unavailable on server).",
                    )
                    .font(crate::views::FONT_MONO)
                    .size(12)
                    .color(p.muted_foreground),
                )
                .padding(16),
            );
        }

        iced::widget::container(rows)
            .width(iced::Length::Fill)
            .style(crate::theme::framed_panel_style(p))
            .into()
    }

    fn view_api_token_row<'a>(
        &'a self,
        p: crate::theme::KilnPalette,
        tok: &'a crate::core::ApiTokenView,
    ) -> iced::Element<'a, crate::shell::Message> {
        let is_revoked = tok.revoked_at_ms.is_some();
        let (status_label, status_tone) = if is_revoked {
            ("REVOKED", crate::theme::SignalTone::Danger)
        } else {
            ("ACTIVE", crate::theme::SignalTone::Success)
        };
        let repos_summary = if tok.allowed_repos.is_empty() {
            "repos: none".to_owned()
        } else {
            format!("repos: {}", tok.allowed_repos.join(", "))
        };
        let label_prefix = if tok.label.is_empty() {
            String::new()
        } else {
            format!("{}  ·  ", tok.label)
        };

        let mut tok_row = iced::widget::row![
            iced::widget::column![
                iced::widget::row![
                    crate::views::signal_badge(
                        p,
                        crate::theme::SignalTone::Info,
                        tok.role.to_uppercase(),
                    ),
                    crate::views::signal_badge(p, status_tone, status_label.to_owned()),
                    iced::widget::text(crate::core::abbreviate_id(&tok.token_id, 22))
                        .font(crate::views::FONT_MONO_BOLD)
                        .size(13)
                        .color(p.foreground)
                        .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
                        .width(iced::Length::Fill),
                ]
                .spacing(8)
                .align_y(iced::Alignment::Center)
                .width(iced::Length::Fill),
                iced::widget::text(format!(
                    "{label_prefix}owner: {}  ·  {repos_summary}",
                    tok.owner
                ))
                .font(crate::views::FONT_MONO)
                .size(11)
                .color(p.muted_foreground)
                .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
            ]
            .spacing(4)
            .width(iced::Length::Fill),
        ]
        .spacing(8)
        .align_y(iced::Alignment::Center);

        if !is_revoked {
            tok_row = tok_row.push(self.view_token_revoke_button(p, &tok.token_id, is_revoked));
        }

        iced::widget::container(tok_row)
            .padding([10, 16])
            .width(iced::Length::Fill)
            .into()
    }

    fn view_token_revoke_button<'a>(
        &self,
        p: crate::theme::KilnPalette,
        token_id: &str,
        is_revoked: bool,
    ) -> iced::Element<'a, crate::shell::Message> {
        let auth = self.caller_auth_context();
        let revoke_msg = crate::core::prove_token_revoke(&auth, token_id, is_revoked)
            .ok()
            .map(|witness| {
                crate::shell::Message::RequestMutation(crate::core::PendingMutation::RevokeToken {
                    witness,
                })
            });
        iced::widget::button(
            iced::widget::text("REVOKE")
                .font(crate::views::FONT_MONO_BOLD)
                .size(11)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .style(crate::theme::danger_button_style(p))
        .padding([5, 10])
        .on_press_maybe(revoke_msg)
        .into()
    }
}
