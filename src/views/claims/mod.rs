//! Active claims, session renewals, fairness strip, and API tokens view.

mod keys;

impl crate::shell::CockpitApp {
    pub(crate) fn view_claims(
        &self,
        p: crate::theme::KilnPalette,
    ) -> iced::Element<'_, crate::shell::Message> {
        let auth = self.caller_auth_context();
        let now_ms = crate::client::unix_now_ms();
        let session_bar = self.view_claims_session_bar(p, &auth);

        let mut rows = iced::widget::column![
            crate::views::panel_header(
                p,
                "ACTIVE FLEET CLAIMS",
                "HARDENED BOUNDS · 30M MACHINE / 60M DEFAULT / 4H REPO",
            ),
            iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)),
            iced::widget::container(session_bar)
                .padding([8, 16])
                .width(iced::Length::Fill)
                .style(crate::theme::table_head_style(p)),
            iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)),
        ];

        let mut count = 0usize;
        for claim in &self.snapshot.claims {
            if !crate::core::matches_filter(&self.filter, &claim.scope)
                && !crate::core::matches_filter(&self.filter, &claim.holder)
                && !crate::core::matches_filter(&self.filter, &claim.purpose)
            {
                continue;
            }
            if count > 0 {
                rows = rows.push(
                    iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)),
                );
            }
            count += 1;
            rows = rows.push(self.view_claim_row(p, claim, &auth, now_ms));
        }

        if count == 0 {
            rows = rows.push(
                iced::widget::container(
                    iced::widget::text("No matching active claims.")
                        .font(crate::views::FONT_MONO)
                        .size(12)
                        .color(p.muted_foreground),
                )
                .padding(16),
            );
        }

        let claims_panel = iced::widget::container(rows)
            .width(iced::Length::Fill)
            .style(crate::theme::framed_panel_style(p));

        iced::widget::column![claims_panel, self.view_api_tokens_panel(p)]
            .spacing(12)
            .into()
    }

    fn view_claims_session_bar(
        &self,
        p: crate::theme::KilnPalette,
        auth: &crate::core::CallerAuthContext<'_>,
    ) -> iced::Element<'_, crate::shell::Message> {
        let active_sessions =
            crate::core::active_claim_sessions(&self.snapshot.claims, &self.snapshot.claim_meta);
        let session_placeholder = active_sessions
            .first()
            .map(|(s, _)| s.as_str())
            .unwrap_or("session id");
        let can_renew_default_session = self.prove_renew_session(None).is_ok();

        let session_controls = iced::widget::row![
            iced::widget::text("BATCH RENEW")
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .color(p.muted_foreground)
                .wrapping(iced::widget::text::Wrapping::None),
            iced::widget::text_input(session_placeholder, &self.claim_renew_session_input)
                .style(crate::theme::input_style(p))
                .on_input(crate::shell::Message::ClaimRenewSessionInputChanged)
                .padding([5, 8])
                .size(11)
                .width(iced::Length::Fill),
            iced::widget::button(
                iced::widget::text("RENEW SESSION")
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(10)
                    .wrapping(iced::widget::text::Wrapping::None),
            )
            .style(crate::theme::primary_button_style(p))
            .padding([5, 10])
            .on_press_maybe(
                can_renew_default_session
                    .then_some(crate::shell::Message::RequestRenewSession(None))
            ),
        ]
        .spacing(8)
        .align_y(iced::Alignment::Center)
        .width(iced::Length::Fill);

        let mut session_bar = iced::widget::column![session_controls]
            .spacing(6)
            .width(iced::Length::Fill);
        if !active_sessions.is_empty() {
            session_bar = session_bar.push(Self::view_session_chips(p, &active_sessions, auth));
        }
        session_bar.into()
    }

    fn view_session_chips<'a>(
        p: crate::theme::KilnPalette,
        active_sessions: &[(String, usize)],
        auth: &crate::core::CallerAuthContext<'_>,
    ) -> iced::Element<'a, crate::shell::Message> {
        let mut session_items: Vec<iced::Element<'a, crate::shell::Message>> =
            Vec::with_capacity(active_sessions.len());
        for (sess, sess_count) in active_sessions {
            let chip_msg = crate::core::prove_session_renew(auth, sess)
                .ok()
                .map(|_| crate::shell::Message::RequestRenewSession(Some(sess.clone())));
            session_items.push(
                iced::widget::button(
                    iced::widget::text(format!("{sess} ({sess_count})"))
                        .font(crate::views::FONT_MONO)
                        .size(10)
                        .wrapping(iced::widget::text::Wrapping::None),
                )
                .style(crate::theme::secondary_button_style(p))
                .padding([4, 8])
                .on_press_maybe(chip_msg)
                .into(),
            );
        }
        crate::views::wrap_row(session_items)
            .spacing(6.0)
            .line_spacing(6.0)
            .into()
    }

    fn view_claim_row<'a>(
        &'a self,
        p: crate::theme::KilnPalette,
        claim: &'a crate::core::ClaimRow,
        auth: &crate::core::CallerAuthContext<'_>,
        now_ms: u64,
    ) -> iced::Element<'a, crate::shell::Message> {
        let claim_meta = self.snapshot.claim_meta.get(&claim.identity);
        let pulse_agent = find_pulse_agent(self.snapshot.fleet_pulse.as_ref(), claim);
        let title_row = Self::view_claim_title_row(p, claim, claim_meta, pulse_agent, now_ms);
        let (renew_msg, release_msg) = Self::prove_claim_actions(claim, claim_meta, auth, now_ms);

        let mut info_col = iced::widget::column![
            title_row,
            iced::widget::text(format!("{}  ·  {}", claim.holder, claim.purpose))
                .size(12)
                .color(p.muted_foreground)
                .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
        ]
        .spacing(4)
        .width(iced::Length::Fill);

        if let Some(agent) = pulse_agent
            && !agent.touched_sample.is_empty()
        {
            let sample: Vec<&str> = agent
                .touched_sample
                .iter()
                .take(3)
                .map(String::as_str)
                .collect();
            info_col = info_col.push(
                iced::widget::text(format!("TOUCHED: {}", sample.join(", ")))
                    .font(crate::views::FONT_MONO)
                    .size(10)
                    .color(p.muted_foreground)
                    .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
            );
        }

        let claim_row = iced::widget::row![
            info_col,
            iced::widget::button(
                iced::widget::text(format!(
                    "+{}M RENEW",
                    crate::core::claim_renew_minutes_for_scope(&claim.scope)
                ))
                .font(crate::views::FONT_MONO_BOLD)
                .size(11)
                .wrapping(iced::widget::text::Wrapping::None),
            )
            .style(crate::theme::secondary_button_style(p))
            .padding([5, 10])
            .on_press_maybe(renew_msg),
            iced::widget::button(
                iced::widget::text("RELEASE")
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(11)
                    .wrapping(iced::widget::text::Wrapping::None),
            )
            .style(crate::theme::danger_button_style(p))
            .padding([5, 10])
            .on_press_maybe(release_msg),
        ]
        .spacing(8)
        .align_y(iced::Alignment::Center);

        iced::widget::container(claim_row)
            .padding([10, 16])
            .width(iced::Length::Fill)
            .into()
    }

    fn view_claim_title_row<'a>(
        p: crate::theme::KilnPalette,
        claim: &'a crate::core::ClaimRow,
        claim_meta: Option<&crate::core::ClaimItemMeta>,
        pulse_agent: Option<&crate::core::ActiveAgentSummary>,
        now_ms: u64,
    ) -> iced::Element<'a, crate::shell::Message> {
        let short_id = crate::core::abbreviate_id(&claim.identity, 8);
        let fence = format!("#{}", claim.fence);
        let mut chips: Vec<iced::Element<'a, crate::shell::Message>> = vec![
            crate::views::signal_badge(p, crate::theme::SignalTone::Info, fence),
            crate::views::chrome::copy_chip(p, short_id, claim.identity.clone()),
        ];

        if let Some(expires_ms) = claim_meta.and_then(|m| m.expires_ms).or(claim.expires_ms) {
            let ttl = crate::core::classify_claim_ttl_badge(expires_ms, now_ms);
            chips.push(crate::views::signal_badge(p, ttl.tone, ttl.label));
        }
        if let Some(extra_badge) =
            pulse_agent.and_then(|a| format_extra_scopes_badge(a.extra_scope_count))
        {
            chips.push(crate::views::signal_badge(
                p,
                crate::theme::SignalTone::Queued,
                extra_badge,
            ));
        }
        if let Some(touched_badge) =
            pulse_agent.and_then(|a| format_touched_files_badge(a.touched_count))
        {
            chips.push(crate::views::signal_badge(
                p,
                crate::theme::SignalTone::Success,
                touched_badge,
            ));
        }
        iced::widget::column![
            crate::views::wrap_row(chips)
                .spacing(6.0)
                .line_spacing(4.0),
            iced::widget::text(&claim.scope)
                .font(crate::views::FONT_MONO_BOLD)
                .size(13)
                .color(p.foreground)
                .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
                .width(iced::Length::Fill),
        ]
        .spacing(4)
        .width(iced::Length::Fill)
        .into()
    }

    fn prove_claim_actions(
        claim: &crate::core::ClaimRow,
        claim_meta: Option<&crate::core::ClaimItemMeta>,
        auth: &crate::core::CallerAuthContext<'_>,
        now_ms: u64,
    ) -> (Option<crate::shell::Message>, Option<crate::shell::Message>) {
        let expires_ms = claim_meta.and_then(|m| m.expires_ms).or(claim.expires_ms);
        let is_open = claim.state.as_deref().is_none_or(|s| {
            s.trim().eq_ignore_ascii_case("open") || s.trim().eq_ignore_ascii_case("active")
        });
        let holder_host = claim_meta
            .and_then(|m| m.host.as_deref())
            .or_else(|| claim.holder.rsplit_once('@').map(|(_, host)| host));
        let renew_msg = crate::core::prove_claim_renew(
            auth,
            &kiln_fleet_core::action_witnesses::ClaimRenewInput {
                identity: &claim.identity,
                fence: claim.fence,
                is_open,
                expires_ms,
                now_ms,
                holder_host,
            },
        )
        .ok()
        .map(|witness| {
            crate::shell::Message::RequestMutation(crate::core::PendingMutation::RenewClaim {
                witness,
                scope: claim.scope.clone(),
            })
        });
        let release_msg = crate::core::prove_claim_release(
            auth,
            &claim.identity,
            claim.fence,
            is_open,
            holder_host,
        )
        .ok()
        .map(|witness| {
            crate::shell::Message::RequestMutation(crate::core::PendingMutation::ReleaseClaim {
                witness,
                scope: claim.scope.clone(),
            })
        });
        (renew_msg, release_msg)
    }
}

/// Match a claim row against the live `fleet_pulse` active-agent telemetry by `claim_id`
/// or positive `fence` number.
fn find_pulse_agent<'a>(
    pulse: Option<&'a crate::core::FleetPulseSnapshot>,
    claim: &crate::core::ClaimRow,
) -> Option<&'a crate::core::ActiveAgentSummary> {
    let agents = &pulse?.active_agents;
    agents
        .iter()
        .find(|a| !a.claim_id.is_empty() && a.claim_id == claim.identity)
        .or_else(|| {
            (claim.fence > 0)
                .then(|| agents.iter().find(|a| a.fence == claim.fence))
                .flatten()
        })
}

fn format_extra_scopes_badge(extra_scope_count: usize) -> Option<String> {
    match extra_scope_count {
        0 => None,
        1 => Some("+1 SCOPE".to_owned()),
        n => Some(format!("+{n} SCOPES")),
    }
}

fn format_touched_files_badge(touched_count: usize) -> Option<String> {
    match touched_count {
        0 => None,
        1 => Some("1 FILE TOUCHED".to_owned()),
        n => Some(format!("{n} FILES TOUCHED")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_extra_scopes_and_touched_files_badges() {
        assert_eq!(format_extra_scopes_badge(0), None);
        assert_eq!(format_extra_scopes_badge(1), Some("+1 SCOPE".to_owned()));
        assert_eq!(format_extra_scopes_badge(4), Some("+4 SCOPES".to_owned()));

        assert_eq!(format_touched_files_badge(0), None);
        assert_eq!(
            format_touched_files_badge(1),
            Some("1 FILE TOUCHED".to_owned())
        );
        assert_eq!(
            format_touched_files_badge(7),
            Some("7 FILES TOUCHED".to_owned())
        );
    }

    #[test]
    fn matches_pulse_agent_by_claim_id_or_fence() {
        let pulse = crate::core::FleetPulseSnapshot {
            active_agents: vec![crate::core::ActiveAgentSummary {
                claim_id: "claim-abc".to_owned(),
                fence: 4248,
                extra_scope_count: 3,
                touched_count: 5,
                ..crate::core::ActiveAgentSummary::default()
            }],
            ..crate::core::FleetPulseSnapshot::default()
        };
        let by_id = crate::core::ClaimRow {
            identity: "claim-abc".to_owned(),
            scope: "onixresearch/kiln-cockpit-gui src".to_owned(),
            holder: "antigravity@britton-desktop".to_owned(),
            fence: 0,
            purpose: "pass 11".to_owned(),
            expires_ms: None,
            state: None,
        };
        assert_eq!(
            find_pulse_agent(Some(&pulse), &by_id).map(|a| (a.extra_scope_count, a.touched_count)),
            Some((3, 5))
        );

        let by_fence = crate::core::ClaimRow {
            identity: "different-id".to_owned(),
            fence: 4248,
            ..by_id
        };
        assert_eq!(
            find_pulse_agent(Some(&pulse), &by_fence).map(|a| a.fence),
            Some(4248)
        );
    }
}
