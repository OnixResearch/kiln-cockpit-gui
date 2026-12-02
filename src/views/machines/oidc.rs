//! Workload identity (OIDC / JWKS) panel.

impl crate::shell::CockpitApp {
    pub(super) fn view_workload_identity_panel(
        &self,
        p: crate::theme::KilnPalette,
    ) -> iced::Element<'_, crate::shell::Message> {
        let mut panel = iced::widget::column![
            crate::views::panel_header(
                p,
                "WORKLOAD IDENTITY (OIDC / JWKS)",
                "/.WELL-KNOWN/OPENID-CONFIGURATION · /.WELL-KNOWN/JWKS.JSON",
            ),
            iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)),
        ];

        if let Some(wi) = &self.snapshot.workload_identity {
            panel = panel.push(Self::view_workload_identity_body(p, wi));
        } else {
            panel = panel.push(
                iced::widget::container(
                    iced::widget::text(
                        "Workload Identity OIDC/JWKS unavailable (older server or endpoint 404).",
                    )
                    .font(crate::views::FONT_MONO)
                    .size(11)
                    .color(p.muted_foreground),
                )
                .padding([12, 16])
                .width(iced::Length::Fill),
            );
        }

        iced::widget::container(panel)
            .width(iced::Length::Fill)
            .style(crate::theme::framed_panel_style(p))
            .into()
    }

    fn view_workload_identity_body<'a>(
        p: crate::theme::KilnPalette,
        wi: &'a crate::core::WorkloadIdentityView,
    ) -> iced::Element<'a, crate::shell::Message> {
        let kid_text = wi.active_kid.as_deref().map_or_else(
            || "none".to_owned(),
            |kid| crate::core::abbreviate_id(kid, 16),
        );
        let auth_badge = if crate::client::has_bearer_token() {
            crate::views::signal_badge(
                p,
                crate::theme::SignalTone::Success,
                "BEARER AUTH".to_owned(),
            )
        } else {
            crate::views::signal_badge(p, crate::theme::SignalTone::Queued, "PEER AUTH".to_owned())
        };
        let body = iced::widget::column![
            iced::widget::row![
                crate::views::signal_badge(
                    p,
                    crate::theme::SignalTone::Info,
                    format!("KID: {kid_text}"),
                ),
                crate::views::signal_badge(
                    p,
                    if wi.key_count > 0 {
                        crate::theme::SignalTone::Success
                    } else {
                        crate::theme::SignalTone::Warning
                    },
                    format!("JWKS KEYS: {}", wi.key_count),
                ),
                auth_badge,
            ]
            .spacing(8)
            .align_y(iced::Alignment::Center),
            iced::widget::text(format!("ISSUER: {}  ·  JWKS: {}", wi.issuer, wi.jwks_uri))
                .font(crate::views::FONT_MONO)
                .size(11)
                .color(p.muted_foreground)
                .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
        ]
        .spacing(6);
        iced::widget::container(body)
            .padding([12, 16])
            .width(iced::Length::Fill)
            .into()
    }
}
