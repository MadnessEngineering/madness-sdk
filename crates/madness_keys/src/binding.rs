//! Bindings (what a shortcut file says) and keystrokes (what a platform
//! delivers for one).
//!
//! Two spellings parse. Electron accelerators, `CmdOrCtrl+Shift+T`, are what
//! Madness Desktop and Inventorium store and what shared files are written in.
//! Warp's dash form, `cmdorctrl-shift-t`, is what Shellomancy's settings use.
//! The dash form, its trailing-dash minus key (`cmd--`) and the macOS symbol
//! order (⌃⌥⇧⌘) follow Warp's warpui_core keymap (MIT; see
//! THIRD_PARTY_NOTICES.md).

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::Platform;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ParseError {
    Empty,
    /// A separator with nothing after it, as in `Ctrl+`.
    MissingKey(String),
    /// Two separators in a row, or a key in a modifier's place.
    Malformed(String),
    UnknownModifier(String),
    UnknownKey(String),
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ParseError::Empty => write!(f, "empty binding"),
            ParseError::MissingKey(s) => write!(f, "`{s}` has modifiers but no key"),
            ParseError::Malformed(s) => write!(f, "`{s}` is not a binding"),
            ParseError::UnknownModifier(m) => write!(f, "unknown modifier `{m}`"),
            ParseError::UnknownKey(k) => write!(f, "unknown key `{k}`"),
        }
    }
}

impl std::error::Error for ParseError {}

/// A key, by its Electron accelerator name: `T`, `7`, `F5`, `Enter`, `Up`,
/// `Space`, `Plus`, or a punctuation character such as `,` or `[`.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Key(String);

/// Named keys: the Electron name, then every spelling that reads as it
/// (Electron's, Warp's and DOM `KeyboardEvent.key`'s), lowercase.
const NAMED_KEYS: &[(&str, &[&str])] = &[
    ("Enter", &["enter", "return"]),
    ("Escape", &["escape", "esc"]),
    ("Tab", &["tab"]),
    ("Space", &["space", " "]),
    ("Backspace", &["backspace"]),
    ("Delete", &["delete", "del"]),
    ("Insert", &["insert"]),
    ("Up", &["up", "arrowup"]),
    ("Down", &["down", "arrowdown"]),
    ("Left", &["left", "arrowleft"]),
    ("Right", &["right", "arrowright"]),
    ("Home", &["home"]),
    ("End", &["end"]),
    ("PageUp", &["pageup"]),
    ("PageDown", &["pagedown"]),
    ("Plus", &["plus", "+"]),
];

/// Punctuation keys that are their own name.
const PUNCTUATION: &str = "-=,./;'`[]\\";

impl Key {
    /// Read a key name in any of the spellings above. Letters are
    /// case-insensitive (`t` and `T` are the same key; Shift is a modifier).
    pub fn parse(name: &str) -> Result<Key, ParseError> {
        let lower = name.to_ascii_lowercase();
        if let Some((canonical, _)) = NAMED_KEYS
            .iter()
            .find(|(_, spellings)| spellings.contains(&lower.as_str()))
        {
            return Ok(Key((*canonical).to_string()));
        }
        let mut chars = name.chars();
        if let (Some(c), None) = (chars.next(), chars.next()) {
            if c.is_ascii_alphanumeric() {
                return Ok(Key(c.to_ascii_uppercase().to_string()));
            }
            if PUNCTUATION.contains(c) {
                return Ok(Key(c.to_string()));
            }
        }
        if let Some(n) = lower.strip_prefix('f').and_then(|n| n.parse::<u8>().ok()) {
            if (1..=24).contains(&n) {
                return Ok(Key(format!("F{n}")));
            }
        }
        Err(ParseError::UnknownKey(name.to_string()))
    }

    /// The Electron name.
    pub fn name(&self) -> &str {
        &self.0
    }

    fn is_letter(&self) -> bool {
        self.0.len() == 1 && self.0.as_bytes()[0].is_ascii_alphabetic()
    }

    /// Warp spells keys in lowercase and has no name for plus.
    fn warp_name(&self) -> String {
        match self.0.as_str() {
            "Plus" => "+".to_string(),
            other => other.to_ascii_lowercase(),
        }
    }

    fn display(&self, platform: Platform) -> &str {
        if platform.is_mac() {
            match self.0.as_str() {
                "Enter" => return "↩",
                "Escape" => return "⎋",
                "Tab" => return "⇥",
                "Backspace" => return "⌫",
                "Delete" => return "⌦",
                "Up" => return "↑",
                "Down" => return "↓",
                "Left" => return "←",
                "Right" => return "→",
                _ => {}
            }
        }
        match self.0.as_str() {
            "Plus" => "+",
            other => other,
        }
    }
}

/// A shortcut as a file spells it, before it meets a platform.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Binding {
    /// Cmd on a Mac, Ctrl elsewhere: the platform's primary modifier.
    pub cmd_or_ctrl: bool,
    /// Cmd on a Mac; the Windows or Super key elsewhere (Electron's `Meta`).
    pub meta: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub key: Key,
}

impl Binding {
    /// A binding with no modifiers.
    pub fn key(key: Key) -> Binding {
        Binding {
            cmd_or_ctrl: false,
            meta: false,
            ctrl: false,
            alt: false,
            shift: false,
            key,
        }
    }

    /// The canonical Electron form: `CmdOrCtrl`, `Meta`, `Ctrl`, `Alt`,
    /// `Shift`, then the key. This is also what `Display` prints.
    pub fn electron(&self) -> String {
        let mut parts: Vec<&str> = Vec::new();
        for (on, name) in [
            (self.cmd_or_ctrl, "CmdOrCtrl"),
            (self.meta, "Meta"),
            (self.ctrl, "Ctrl"),
            (self.alt, "Alt"),
            (self.shift, "Shift"),
        ] {
            if on {
                parts.push(name);
            }
        }
        parts.push(self.key.name());
        parts.join("+")
    }

    /// Warp's dash form, as Shellomancy's settings spell it: `cmdorctrl`,
    /// `ctrl`, `alt`, `shift`, `cmd` (Warp's name for Meta), then the key.
    /// Warp writes a letter in uppercase when Shift is held.
    pub fn warp(&self) -> String {
        let mut s = String::new();
        for (on, name) in [
            (self.cmd_or_ctrl, "cmdorctrl-"),
            (self.ctrl, "ctrl-"),
            (self.alt, "alt-"),
            (self.shift, "shift-"),
            (self.meta, "cmd-"),
        ] {
            if on {
                s.push_str(name);
            }
        }
        if self.shift && self.key.is_letter() {
            s.push_str(self.key.name());
        } else {
            s.push_str(&self.key.warp_name());
        }
        s
    }

    /// The keys this binding means on `platform`.
    pub fn on(&self, platform: Platform) -> Keystroke {
        Keystroke {
            meta: self.meta || (self.cmd_or_ctrl && platform.is_mac()),
            ctrl: self.ctrl || (self.cmd_or_ctrl && !platform.is_mac()),
            alt: self.alt,
            shift: self.shift,
            key: self.key.clone(),
        }
    }

    /// How to show it on `platform`: `⇧⌘T` on a Mac, `Ctrl+Shift+T` elsewhere.
    pub fn display(&self, platform: Platform) -> String {
        self.on(platform).display(platform)
    }

    pub fn has_modifier(&self) -> bool {
        self.cmd_or_ctrl || self.meta || self.ctrl || self.alt || self.shift
    }
}

impl FromStr for Binding {
    type Err = ParseError;

    fn from_str(source: &str) -> Result<Binding, ParseError> {
        let s = source.trim();
        if s.is_empty() {
            return Err(ParseError::Empty);
        }
        // Electron separates with '+', Warp with '-'. A string with a '+' is
        // read the Electron way first; Warp's `cmd-+` (plus as the key) only
        // parses the other way, so a failure gets one retry with '-'.
        if s.contains('+') {
            match parse_with(s, '+') {
                Err(e) if s.contains('-') => parse_with(s, '-').map_err(|_| e),
                result => result,
            }
        } else {
            parse_with(s, '-')
        }
    }
}

fn parse_with(s: &str, separator: char) -> Result<Binding, ParseError> {
    let (modifiers, key) = split(s, separator)?;
    let mut binding = Binding::key(Key::parse(key)?);
    for modifier in modifiers {
        match modifier.to_ascii_lowercase().as_str() {
            "cmdorctrl" | "commandorcontrol" => binding.cmd_or_ctrl = true,
            "cmd" | "command" | "meta" | "super" => binding.meta = true,
            "ctrl" | "control" => binding.ctrl = true,
            "alt" | "option" | "opt" => binding.alt = true,
            "shift" => binding.shift = true,
            "" => return Err(ParseError::Malformed(s.to_string())),
            _ => return Err(ParseError::UnknownModifier(modifier.to_string())),
        }
    }
    Ok(binding)
}

/// Split into modifiers and the key. A trailing doubled separator names the
/// separator key itself: `Ctrl++` is Ctrl and plus, `cmd--` is Cmd and minus.
fn split(s: &str, separator: char) -> Result<(Vec<&str>, &str), ParseError> {
    if s.chars().count() == 1 {
        // A bare key, separator characters included.
        return Ok((Vec::new(), s));
    }
    if s.ends_with(separator) {
        let head = &s[..s.len() - 1];
        let Some(modifiers) = head.strip_suffix(separator) else {
            return Err(ParseError::MissingKey(s.to_string()));
        };
        let key = &s[s.len() - 1..];
        let modifiers = if modifiers.is_empty() {
            Vec::new()
        } else {
            modifiers.split(separator).collect()
        };
        return Ok((modifiers, key));
    }
    let mut parts: Vec<&str> = s.split(separator).collect();
    let key = parts.pop().unwrap_or_default();
    if key.is_empty() {
        return Err(ParseError::Malformed(s.to_string()));
    }
    Ok((parts, key))
}

impl fmt::Display for Binding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.electron())
    }
}

impl Serialize for Binding {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.electron())
    }
}

impl<'de> Deserialize<'de> for Binding {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Binding, D::Error> {
        let text = String::deserialize(deserializer)?;
        text.parse().map_err(serde::de::Error::custom)
    }
}

/// The keys a platform actually delivers: `CmdOrCtrl` already resolved. Two
/// bindings conflict on a platform when their keystrokes are equal.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Keystroke {
    /// Cmd on a Mac; the Windows or Super key elsewhere.
    pub meta: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub key: Key,
}

impl Keystroke {
    /// `⌃⌥⇧⌘T` (Apple's order, no separators) on a Mac; `Ctrl+Alt+Shift+Win+T`
    /// on Windows and `…+Super+T` on Linux.
    pub fn display(&self, platform: Platform) -> String {
        let key = self.key.display(platform);
        if platform.is_mac() {
            let mut s = String::new();
            for (on, symbol) in [
                (self.ctrl, "⌃"),
                (self.alt, "⌥"),
                (self.shift, "⇧"),
                (self.meta, "⌘"),
            ] {
                if on {
                    s.push_str(symbol);
                }
            }
            s.push_str(key);
            s
        } else {
            let meta = if platform == Platform::Windows {
                "Win"
            } else {
                "Super"
            };
            let mut parts: Vec<&str> = Vec::new();
            for (on, name) in [
                (self.ctrl, "Ctrl"),
                (self.alt, "Alt"),
                (self.shift, "Shift"),
                (self.meta, meta),
            ] {
                if on {
                    parts.push(name);
                }
            }
            parts.push(key);
            parts.join("+")
        }
    }
}
