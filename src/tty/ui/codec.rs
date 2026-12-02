//! VT/ANSI keyboard encoding for `iced::keyboard::Key` + `Modifiers`.

/// Compute the xterm CSI modifier parameter (`1 + shift + 2*alt + 4*ctrl`) when any
/// modifier is active, or `None` for unmodified keys.
#[must_use]
fn xterm_modifier_param(modifiers: iced::keyboard::Modifiers) -> Option<u8> {
    let mut bits = 0u8;
    if modifiers.shift() {
        bits |= 1;
    }
    if modifiers.alt() {
        bits |= 2;
    }
    if modifiers.control() {
        bits |= 4;
    }
    (bits > 0).then_some(bits + 1)
}

/// Convert an `iced::keyboard::Key` + `Modifiers` press into VT/ANSI bytes.
#[must_use]
pub fn encode_iced_key_to_vt(
    key: &iced::keyboard::Key,
    modifiers: iced::keyboard::Modifiers,
    text: Option<&str>,
) -> Option<Vec<u8>> {
    if modifiers.control()
        && let iced::keyboard::Key::Character(ch) = key
        && let Some(bytes) = encode_ctrl_character(ch.as_str(), modifiers)
    {
        return Some(bytes);
    }

    match key {
        iced::keyboard::Key::Named(named) => encode_named_key(*named, modifiers),
        iced::keyboard::Key::Character(ch) => encode_character_key(ch.as_str(), modifiers, text),
        iced::keyboard::Key::Unidentified => None,
    }
}

fn encode_ctrl_character(ch: &str, modifiers: iced::keyboard::Modifiers) -> Option<Vec<u8>> {
    let first = ch.chars().next()?;
    if first.is_ascii_alphabetic() {
        let upper = first.to_ascii_uppercase() as u8;
        let ctrl_byte = upper.saturating_sub(b'A').saturating_add(1);
        return Some(if modifiers.alt() {
            vec![0x1b, ctrl_byte]
        } else {
            vec![ctrl_byte]
        });
    }
    let byte = match first {
        '[' => 0x1b,
        '\\' => 0x1c,
        ']' => 0x1d,
        '^' => 0x1e,
        '_' => 0x1f,
        ' ' => 0x00,
        _ => return None,
    };
    Some(vec![byte])
}

fn encode_named_key(
    named: iced::keyboard::key::Named,
    modifiers: iced::keyboard::Modifiers,
) -> Option<Vec<u8>> {
    if let Some(mod_param) = xterm_modifier_param(modifiers)
        && let Some(bytes) = encode_modified_named_key(named, mod_param)
    {
        return Some(bytes);
    }
    encode_unmodified_named_key(named, modifiers).map(<[u8]>::to_vec)
}

fn encode_modified_named_key(named: iced::keyboard::key::Named, mod_param: u8) -> Option<Vec<u8>> {
    let encoded = match named {
        iced::keyboard::key::Named::ArrowUp => format!("\x1b[1;{mod_param}A"),
        iced::keyboard::key::Named::ArrowDown => format!("\x1b[1;{mod_param}B"),
        iced::keyboard::key::Named::ArrowRight => format!("\x1b[1;{mod_param}C"),
        iced::keyboard::key::Named::ArrowLeft => format!("\x1b[1;{mod_param}D"),
        iced::keyboard::key::Named::Home => format!("\x1b[1;{mod_param}H"),
        iced::keyboard::key::Named::End => format!("\x1b[1;{mod_param}F"),
        iced::keyboard::key::Named::Insert => format!("\x1b[2;{mod_param}~"),
        iced::keyboard::key::Named::Delete => format!("\x1b[3;{mod_param}~"),
        iced::keyboard::key::Named::PageUp => format!("\x1b[5;{mod_param}~"),
        iced::keyboard::key::Named::PageDown => format!("\x1b[6;{mod_param}~"),
        _ => return None,
    };
    Some(encoded.into_bytes())
}

fn encode_unmodified_named_key(
    named: iced::keyboard::key::Named,
    modifiers: iced::keyboard::Modifiers,
) -> Option<&'static [u8]> {
    let seq: &'static [u8] = match named {
        iced::keyboard::key::Named::Enter => encode_enter(modifiers),
        iced::keyboard::key::Named::Backspace => encode_backspace(modifiers),
        iced::keyboard::key::Named::Tab => encode_tab(modifiers),
        iced::keyboard::key::Named::Escape => b"\x1b",
        iced::keyboard::key::Named::Space => encode_space(modifiers),
        iced::keyboard::key::Named::ArrowUp => b"\x1b[A",
        iced::keyboard::key::Named::ArrowDown => b"\x1b[B",
        iced::keyboard::key::Named::ArrowRight => b"\x1b[C",
        iced::keyboard::key::Named::ArrowLeft => b"\x1b[D",
        iced::keyboard::key::Named::Home => b"\x1b[H",
        iced::keyboard::key::Named::End => b"\x1b[F",
        iced::keyboard::key::Named::PageUp => b"\x1b[5~",
        iced::keyboard::key::Named::PageDown => b"\x1b[6~",
        iced::keyboard::key::Named::Insert => b"\x1b[2~",
        iced::keyboard::key::Named::Delete => b"\x1b[3~",
        iced::keyboard::key::Named::F1 => b"\x1bOP",
        iced::keyboard::key::Named::F2 => b"\x1bOQ",
        iced::keyboard::key::Named::F3 => b"\x1bOR",
        iced::keyboard::key::Named::F4 => b"\x1bOS",
        iced::keyboard::key::Named::F5 => b"\x1b[15~",
        iced::keyboard::key::Named::F6 => b"\x1b[17~",
        iced::keyboard::key::Named::F7 => b"\x1b[18~",
        iced::keyboard::key::Named::F8 => b"\x1b[19~",
        iced::keyboard::key::Named::F9 => b"\x1b[20~",
        iced::keyboard::key::Named::F10 => b"\x1b[21~",
        iced::keyboard::key::Named::F11 => b"\x1b[23~",
        iced::keyboard::key::Named::F12 => b"\x1b[24~",
        _ => return None,
    };
    Some(seq)
}

fn encode_enter(modifiers: iced::keyboard::Modifiers) -> &'static [u8] {
    if modifiers.alt() { b"\x1b\r" } else { b"\r" }
}

fn encode_backspace(modifiers: iced::keyboard::Modifiers) -> &'static [u8] {
    if modifiers.alt() {
        b"\x1b\x7f"
    } else if modifiers.control() {
        b"\x08"
    } else {
        b"\x7f"
    }
}

fn encode_tab(modifiers: iced::keyboard::Modifiers) -> &'static [u8] {
    if modifiers.shift() { b"\x1b[Z" } else { b"\t" }
}

fn encode_space(modifiers: iced::keyboard::Modifiers) -> &'static [u8] {
    if modifiers.control() {
        b"\x00"
    } else if modifiers.alt() {
        b"\x1b "
    } else {
        b" "
    }
}

fn encode_character_key(
    ch: &str,
    modifiers: iced::keyboard::Modifiers,
    text: Option<&str>,
) -> Option<Vec<u8>> {
    if modifiers.control() {
        return None;
    }
    let payload = text
        .filter(|t| !t.is_empty() && !t.chars().all(char::is_control))
        .unwrap_or(ch);
    if payload.is_empty() {
        return None;
    }
    let mut out = Vec::with_capacity(payload.len() + 1);
    if modifiers.alt() {
        out.push(0x1b);
    }
    out.extend_from_slice(payload.as_bytes());
    Some(out)
}
