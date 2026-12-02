//! Active claims, session renewals, fairness strip, and API tokens view.

use iced::widget::{button, column, container, horizontal_rule, row, text, text_input};
use iced::{Alignment, Element, Length};

use crate::client;
use crate::core::{
    PendingMutation, abbreviate_id, active_claim_sessions, claim_renew_minutes_for_scope,
    classify_claim_ttl_badge, matches_filter, prove_claim_release, prove_claim_renew,
    prove_session_renew, prove_token_revoke,
};
use crate::theme::{self, KilnPalette, SignalTone};
use crate::views::{FONT_MONO, FONT_MONO_BOLD, panel_header, signal_badge, wrap_row};
use crate::{CockpitApp, Message};

impl CockpitApp {
    pub(crate) fn view_claims(&self, p: KilnPalette) -> Element<'_, Message> {
        let auth = self.caller_auth_context();
        let now_ms = client::unix_now_ms();
        let active_sessions =
            active_claim_sessions(&self.snapshot.claims, &self.snapshot.claim_meta);
        let session_placeholder = active_sessions
            .first()
            .map(|(s, _)| s.as_str())
            .unwrap_or("session id");
        let can_renew_default_session = self.prove_renew_session(None).is_ok();

        let session_controls = row![
            text("BATCH RENEW")
                .font(FONT_MONO_BOLD)
                .size(10)
                .color(p.muted_foreground)
                .wrapping(text::Wrapping::None),
            text_input(session_placeholder, &self.claim_renew_session_input)
                .style(theme::input_style(p))
                .on_input(Message::ClaimRenewSessionInputChanged)
                .padding([5, 8])
                .size(11)
                .width(Length::Fill),
            button(
                text("RENEW SESSION")
                    .font(FONT_MONO_BOLD)
                    .size(10)
                    .wrapping(text::Wrapping::None),
            )
            .style(theme::primary_button_style(p))
            .padding([5, 10])
            .on_press_maybe(
                can_renew_default_session.then_some(Message::RequestRenewSession(None))
            ),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .width(Length::Fill);

        let mut session_bar = column![session_controls].spacing(6).width(Length::Fill);
        if !active_sessions.is_empty() {
            let mut session_items: Vec<Element<'_, Message>> =
                Vec::with_capacity(active_sessions.len());
            for (sess, sess_count) in &active_sessions {
                let chip_msg = prove_session_renew(&auth, sess)
                    .ok()
                    .map(|_| Message::RequestRenewSession(Some(sess.clone())));
                session_items.push(
                    button(
                        text(format!("{sess} ({sess_count})"))
                            .font(FONT_MONO)
                            .size(10)
                            .wrapping(text::Wrapping::None),
                    )
                    .style(theme::secondary_button_style(p))
                    .padding([4, 8])
                    .on_press_maybe(chip_msg)
                    .into(),
                );
            }
            session_bar = session_bar.push(wrap_row(session_items).spacing(6.0).line_spacing(6.0));
        }

        let mut rows = column![
            panel_header(
                p,
                "ACTIVE FLEET CLAIMS",
                "HARDENED BOUNDS · 30M MACHINE / 60M DEFAULT / 4H REPO",
            ),
            horizontal_rule(1).style(theme::hairline_rule_style(p)),
            container(session_bar)
                .padding([8, 16])
                .width(Length::Fill)
                .style(theme::table_head_style(p)),
            horizontal_rule(1).style(theme::hairline_rule_style(p)),
        ];

        let mut count = 0usize;
        for c in &self.snapshot.claims {
            if !matches_filter(&self.filter, &c.scope)
                && !matches_filter(&self.filter, &c.holder)
                && !matches_filter(&self.filter, &c.purpose)
            {
                continue;
            }
            if count > 0 {
                rows = rows.push(horizontal_rule(1).style(theme::hairline_rule_style(p)));
            }
            count += 1;

            let claim_meta = self.snapshot.claim_meta.get(&c.identity);
            let mut title_row = row![signal_badge(p, SignalTone::Info, format!("#{}", c.fence)),]
                .spacing(8)
                .align_y(Alignment::Center)
                .width(Length::Fill);

            if let Some(expires_ms) = claim_meta.and_then(|m| m.expires_ms) {
                let ttl = classify_claim_ttl_badge(expires_ms, now_ms);
                title_row = title_row.push(signal_badge(p, ttl.tone, ttl.label));
            }
            title_row = title_row.push(
                text(&c.scope)
                    .font(FONT_MONO_BOLD)
                    .size(13)
                    .color(p.foreground)
                    .wrapping(text::Wrapping::WordOrGlyph)
                    .width(Length::Fill),
            );

            let expires_ms = claim_meta.and_then(|m| m.expires_ms).or(c.expires_ms);
            let is_open = c.state.as_deref().is_none_or(|s| {
                s.trim().eq_ignore_ascii_case("open") || s.trim().eq_ignore_ascii_case("active")
            });
            let holder_host = claim_meta
                .and_then(|m| m.host.as_deref())
                .or_else(|| c.holder.rsplit_once('@').map(|(_, host)| host));
            let renew_msg = prove_claim_renew(
                &auth,
                &c.identity,
                c.fence,
                is_open,
                expires_ms,
                now_ms,
                holder_host,
            )
            .ok()
            .map(|witness| {
                Message::RequestMutation(PendingMutation::RenewClaim {
                    witness,
                    scope: c.scope.clone(),
                })
            });
            let release_msg =
                prove_claim_release(&auth, &c.identity, c.fence, is_open, holder_host)
                    .ok()
                    .map(|witness| {
                        Message::RequestMutation(PendingMutation::ReleaseClaim {
                            witness,
                            scope: c.scope.clone(),
                        })
                    });

            let claim_row = row![
                column![
                    title_row,
                    text(format!("{}  ·  {}", c.holder, c.purpose))
                        .size(12)
                        .color(p.muted_foreground)
                        .wrapping(text::Wrapping::WordOrGlyph),
                ]
                .spacing(4)
                .width(Length::Fill),
                button(
                    text(format!(
                        "+{}M RENEW",
                        claim_renew_minutes_for_scope(&c.scope)
                    ))
                    .font(FONT_MONO_BOLD)
                    .size(11)
                    .wrapping(text::Wrapping::None),
                )
                .style(theme::secondary_button_style(p))
                .padding([5, 10])
                .on_press_maybe(renew_msg),
                button(
                    text("RELEASE")
                        .font(FONT_MONO_BOLD)
                        .size(11)
                        .wrapping(text::Wrapping::None),
                )
                .style(theme::danger_button_style(p))
                .padding([5, 10])
                .on_press_maybe(release_msg),
            ]
            .spacing(8)
            .align_y(Alignment::Center);

            rows = rows.push(container(claim_row).padding([10, 16]).width(Length::Fill));
        }

        if count == 0 {
            rows = rows.push(
                container(
                    text("No matching active claims.")
                        .font(FONT_MONO)
                        .size(12)
                        .color(p.muted_foreground),
                )
                .padding(16),
            );
        }

        let claims_panel = container(rows)
            .width(Length::Fill)
            .style(theme::framed_panel_style(p));

        column![claims_panel, self.view_api_tokens_panel(p)]
            .spacing(12)
            .into()
    }

    fn view_api_tokens_panel(&self, p: KilnPalette) -> Element<'_, Message> {
        let mut rows = column![
            panel_header(
                p,
                "SCOPED API TOKENS",
                "GET /V1/TOKENS · REVOCABLE · SECRETS REDACTED",
            ),
            horizontal_rule(1).style(theme::hairline_rule_style(p)),
        ];

        let mut count = 0usize;
        for tok in &self.snapshot.tokens {
            let repo_matches = tok
                .allowed_repos
                .iter()
                .any(|repo| matches_filter(&self.filter, repo));
            if !matches_filter(&self.filter, &tok.token_id)
                && !matches_filter(&self.filter, &tok.label)
                && !matches_filter(&self.filter, &tok.owner)
                && !matches_filter(&self.filter, &tok.role)
                && !repo_matches
            {
                continue;
            }
            if count > 0 {
                rows = rows.push(horizontal_rule(1).style(theme::hairline_rule_style(p)));
            }
            count += 1;

            let is_revoked = tok.revoked_at_ms.is_some();
            let (status_label, status_tone) = if is_revoked {
                ("REVOKED", SignalTone::Danger)
            } else {
                ("ACTIVE", SignalTone::Success)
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

            let mut tok_row = row![
                column![
                    row![
                        signal_badge(p, SignalTone::Info, tok.role.to_uppercase()),
                        signal_badge(p, status_tone, status_label.to_owned()),
                        text(abbreviate_id(&tok.token_id, 22))
                            .font(FONT_MONO_BOLD)
                            .size(13)
                            .color(p.foreground)
                            .wrapping(text::Wrapping::WordOrGlyph)
                            .width(Length::Fill),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center)
                    .width(Length::Fill),
                    text(format!(
                        "{label_prefix}owner: {}  ·  {repos_summary}",
                        tok.owner
                    ))
                    .font(FONT_MONO)
                    .size(11)
                    .color(p.muted_foreground)
                    .wrapping(text::Wrapping::WordOrGlyph),
                ]
                .spacing(4)
                .width(Length::Fill),
            ]
            .spacing(8)
            .align_y(Alignment::Center);

            if !is_revoked {
                let auth = self.caller_auth_context();
                let revoke_msg = prove_token_revoke(&auth, &tok.token_id, is_revoked)
                    .ok()
                    .map(|witness| {
                        Message::RequestMutation(PendingMutation::RevokeToken { witness })
                    });
                tok_row = tok_row.push(
                    button(
                        text("REVOKE")
                            .font(FONT_MONO_BOLD)
                            .size(11)
                            .wrapping(text::Wrapping::None),
                    )
                    .style(theme::danger_button_style(p))
                    .padding([5, 10])
                    .on_press_maybe(revoke_msg),
                );
            }

            rows = rows.push(container(tok_row).padding([10, 16]).width(Length::Fill));
        }

        if count == 0 {
            rows = rows.push(
                container(
                    text("No matching API tokens (or endpoint unavailable on server).")
                        .font(FONT_MONO)
                        .size(12)
                        .color(p.muted_foreground),
                )
                .padding(16),
            );
        }

        container(rows)
            .width(Length::Fill)
            .style(theme::framed_panel_style(p))
            .into()
    }
}
