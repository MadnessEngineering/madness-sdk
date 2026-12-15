use std::collections::BTreeSet;

use super::*;

fn base() -> &'static Voice {
    voices().iter().find(|v| v.id == BASE_VOICE).unwrap()
}

#[test]
#[cfg(feature = "shellomancy")]
fn default_and_base_voices_are_compiled_in() {
    assert!(voices().iter().any(|v| v.id == DEFAULT_VOICE));
    assert!(
        base().keys().count() > 0,
        "standard has no shellomancy strings"
    );
}

#[test]
fn every_voice_has_exactly_standards_keys() {
    let want: BTreeSet<&str> = base().keys().collect();
    for voice in voices() {
        let have: BTreeSet<&str> = voice.keys().collect();
        assert_eq!(have, want, "voice {} drifts from standard", voice.id);
    }
}

#[test]
fn debug_echoes_its_keys() {
    let debug = voices().iter().find(|v| v.id == "debug").unwrap();
    for key in debug.keys() {
        assert_eq!(debug.get(key), Some(key));
    }
}

#[test]
#[cfg(feature = "shellomancy")]
fn shellomancy_strings_never_say_warp() {
    for voice in voices() {
        for key in voice.keys() {
            let text = voice.get(key).unwrap();
            assert!(
                !text.contains("Warp"),
                "{}:{key} says Warp: {text}",
                voice.id
            );
        }
    }
}

#[test]
#[cfg(feature = "shellomancy")]
fn lookup_falls_back_to_the_key_and_switching_is_checked() {
    assert_eq!(t("shellomancy.no.such.key"), "shellomancy.no.such.key");
    assert!(!set_voice("no-such-voice"));
    assert!(set_voice(BASE_VOICE));
    assert_eq!(t("shellomancy.plugin.update"), "Update Shellomancy plugin");
    assert!(set_voice(DEFAULT_VOICE));
    assert_eq!(active_voice().id, DEFAULT_VOICE);
}

#[test]
fn every_palette_has_a_full_terminal_block() {
    assert!(palettes().len() >= 13);
    for p in palettes() {
        let t = &p.terminal;
        for c in [
            &t.background,
            &t.foreground,
            &t.accent,
            &t.cursor,
            &t.normal.cyan,
            &t.bright.white,
        ] {
            assert!(c.len() == 7 && c.starts_with('#'), "{}: {c}", p.id);
        }
        assert!(t.details == "darker" || t.details == "lighter", "{}", p.id);
    }
}

#[test]
fn tf_fills_named_placeholders_and_keeps_unknown_ones() {
    // A key no voice has comes back as itself, so feed tf a key-shaped template.
    assert_eq!(
        tf("shellomancy.{{a}}.{{b}}", &[("a", "x")]),
        "shellomancy.x.{{b}}"
    );
}

#[test]
fn every_palette_declares_one_mode() {
    for p in palettes() {
        assert!(
            p.mode == "dark" || p.mode == "light",
            "{}: mode {:?}",
            p.id,
            p.mode
        );
    }
    assert!(
        palettes().iter().any(Palette::is_light),
        "no light palette to check against"
    );
}

#[test]
fn core_colours_parse() {
    for p in palettes() {
        let c = &p.core;
        assert!(
            !color::stops(&c.background).is_empty(),
            "{}: background {}",
            p.id,
            c.background
        );
        for (name, value) in [
            ("text", &c.text),
            ("accent", &c.accent),
            ("focus", &c.focus),
            ("border", &c.border),
        ] {
            assert!(Rgba::parse(value).is_some(), "{}: {name} {value}", p.id);
        }
        assert!(c.solid_background().is_some(), "{}", p.id);
    }
}

#[test]
fn text_is_readable_on_every_background_stop() {
    // WCAG AA for body text, against each colour the background passes through.
    for p in palettes() {
        let text = Rgba::parse(&p.core.text).unwrap();
        for stop in color::stops(&p.core.background) {
            let ground = stop.opaque();
            let ratio = contrast(text.over(ground), ground);
            assert!(ratio >= 4.5, "{}: text on {ground} is {ratio:.1}:1", p.id);
        }
    }
}

#[test]
fn mode_matches_what_the_palette_paints() {
    for p in palettes() {
        for stop in color::stops(&p.core.background) {
            let light = stop.opaque().luminance() > 0.4;
            assert_eq!(
                light,
                p.is_light(),
                "{} says {} but paints {}",
                p.id,
                p.mode,
                stop.opaque()
            );
        }
    }
}

#[test]
fn palettes_are_found_by_id() {
    assert_eq!(
        palette("templar-light").map(|p| p.mode.as_str()),
        Some("light")
    );
    assert!(palette("no-such-palette").is_none());
}
