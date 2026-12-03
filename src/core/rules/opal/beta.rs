//! Bounded ANSI escape stripper, Slurm log formatter, job ID validation, and cancel builder.

const MAX_ANSI_ESCAPE_SCAN: usize = 1_048_576;
const MAX_SLURM_LOG_CHARS: usize = 24_000;

fn skip_csi_sequence(chars: &mut std::iter::Peekable<std::str::Chars<'_>>, limit: usize) {
    for _ in 0..limit {
        let Some(ch) = chars.next() else {
            break;
        };
        if ('@'..='~').contains(&ch) {
            break;
        }
    }
}

fn skip_osc_sequence(chars: &mut std::iter::Peekable<std::str::Chars<'_>>, limit: usize) {
    for _ in 0..limit {
        let Some(ch) = chars.next() else {
            break;
        };
        if ch == '\x07' {
            break;
        }
        if ch == '\x1b' && chars.peek() == Some(&'\\') {
            if chars.next().is_none() {
                break;
            }
            break;
        }
    }
}

/// Strip ANSI CSI/OSC escape sequences and unsafe control bytes while
/// preserving newlines and tabs for clean terminal log display.
#[must_use]
pub fn strip_ansi_escape_sequences(raw: &str) -> String {
    let max_steps = raw.len().min(MAX_ANSI_ESCAPE_SCAN);
    let mut out = String::with_capacity(max_steps);
    let mut chars = raw.chars().peekable();
    for _ in 0..max_steps {
        let Some(ch) = chars.next() else {
            break;
        };
        if ch == '\x1b' {
            match chars.peek().copied() {
                Some('[') => {
                    if chars.next().is_some() {
                        skip_csi_sequence(&mut chars, max_steps);
                    }
                }
                Some(']') => {
                    if chars.next().is_some() {
                        skip_osc_sequence(&mut chars, max_steps);
                    }
                }
                Some(_) if chars.next().is_none() => break,
                Some(_) | None => {}
            }
        } else if ch == '\n' || ch == '\t' || !ch.is_control() {
            out.push(ch);
        }
    }
    out
}

fn clean_log_tail(raw: &str) -> String {
    let stripped = strip_ansi_escape_sequences(raw);
    let trimmed = stripped.trim_end();
    if trimmed.chars().count() > MAX_SLURM_LOG_CHARS {
        let tail: String = trimmed
            .chars()
            .rev()
            .take(MAX_SLURM_LOG_CHARS)
            .collect::<String>()
            .chars()
            .rev()
            .collect();
        format!("...(truncated earlier output)...\n{tail}")
    } else {
        trimmed.to_owned()
    }
}

/// Render bounded, ANSI-stripped log text for the Live Slurm terminal panel.
#[must_use]
pub fn format_slurm_job_log_text(
    detail: &super::alpha::SlurmJobDetailView,
    stream: super::alpha::SlurmLogStream,
) -> String {
    let stdout = detail
        .stdout_tail
        .as_deref()
        .map(clean_log_tail)
        .filter(|s| !s.is_empty());
    let stderr = detail
        .stderr_tail
        .as_deref()
        .map(clean_log_tail)
        .filter(|s| !s.is_empty());
    match stream {
        super::alpha::SlurmLogStream::Stdout => {
            stdout.unwrap_or_else(|| "(no stdout output captured yet)".to_owned())
        }
        super::alpha::SlurmLogStream::Stderr => {
            stderr.unwrap_or_else(|| "(no stderr output captured yet)".to_owned())
        }
        super::alpha::SlurmLogStream::Both => match (stdout, stderr) {
            (Some(out), Some(err)) => format!("=== STDOUT ===\n{out}\n\n=== STDERR ===\n{err}"),
            (Some(out), None) => out,
            (None, Some(err)) => format!("=== STDERR ===\n{err}"),
            (None, None) => {
                "(no stdout/stderr output captured yet — waiting for job logs)".to_owned()
            }
        },
    }
}

/// Validate a Slurm job / Kiln correlation path segment (`slurm:13`, `13`, `13_0`,
/// `13.batch`, or a hex/slug correlation ID, `1..=128` bytes, no path traversal).
pub fn validate_slurm_job_id(id: &str) -> Result<String, String> {
    let trimmed = id.trim();
    if trimmed.is_empty() || trimmed.len() > crate::core::MAX_SLURM_JOB_ID_BYTES {
        return Err("Slurm job ID must be 1..=128 characters.".to_owned());
    }
    let body = trimmed.strip_prefix("slurm:").unwrap_or(trimmed);
    if body.is_empty()
        || body == "."
        || body == ".."
        || body.contains("..")
        || body.starts_with('.')
        || body.ends_with('.')
        || !body
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b'.')
    {
        return Err(format!(
            "Slurm job ID '{trimmed}' contains disallowed characters."
        ));
    }
    Ok(trimmed.to_owned())
}

/// Validate and build `(subpath, SlurmCancelRequest)` for `POST /v1/slurm/jobs/{id}/cancel`.
pub fn build_slurm_cancel_request(
    job_id: &str,
    reason: Option<&str>,
) -> Result<(String, kiln_fleet_core::wire_types::SlurmCancelRequest), String> {
    let valid_id = validate_slurm_job_id(job_id)?;
    let cleaned_reason = match reason.map(str::trim).filter(|s| !s.is_empty()) {
        Some(r) => {
            if r.len() > crate::core::MAX_SLURM_CANCEL_REASON_BYTES
                || r.bytes().any(|b| b.is_ascii_control())
            {
                return Err(format!(
                    "Cancel reason must be <= {} bytes without control chars.",
                    crate::core::MAX_SLURM_CANCEL_REASON_BYTES
                ));
            }
            Some(r.to_owned())
        }
        None => None,
    };
    Ok((
        format!("/slurm/jobs/{valid_id}/cancel"),
        kiln_fleet_core::wire_types::SlurmCancelRequest {
            reason: cleaned_reason,
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validate_slurm_job_id_accepts_prefixed_and_step_ids() -> Result<(), String> {
        for valid in [
            "13",
            "slurm:13",
            "slurm:48291_0",
            "slurm:13.batch",
            "be74e219805751aa",
            "job-1_step.0",
        ] {
            let got = validate_slurm_job_id(valid)?;
            if got != valid {
                return Err(format!("expected {valid:?}, got {got:?}"));
            }
        }
        Ok(())
    }

    #[test]
    fn validate_slurm_job_id_rejects_traversal_and_malformed_inputs() -> Result<(), String> {
        for invalid in [
            "",
            "   ",
            "slurm:",
            "slurm:13:extra",
            "../etc/passwd",
            "slurm:../13",
            "13/cancel",
            "13?foo=bar",
            ".hidden",
            "13.",
            "slurm:13..2",
        ] {
            if validate_slurm_job_id(invalid).is_ok() {
                return Err(format!("expected invalid Slurm job ID {invalid:?} to fail"));
            }
        }
        Ok(())
    }
}
