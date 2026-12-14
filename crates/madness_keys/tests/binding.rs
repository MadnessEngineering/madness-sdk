use madness_keys::{Binding, Key, ParseError, Platform};

fn b(s: &str) -> Binding {
    s.parse()
        .unwrap_or_else(|e| panic!("`{s}` should parse: {e}"))
}

#[test]
fn electron_and_warp_spellings_are_the_same_binding() {
    let canonical = b("CmdOrCtrl+Shift+T");
    for spelling in [
        "cmdorctrl-shift-t",
        "cmdorctrl-shift-T",
        "Shift+CmdOrCtrl+T",
        "CommandOrControl+Shift+t",
        "  CmdOrCtrl+Shift+T  ",
    ] {
        assert_eq!(b(spelling), canonical, "{spelling}");
    }
}

#[test]
fn writes_canonical_electron() {
    assert_eq!(b("shift-cmdorctrl-n").electron(), "CmdOrCtrl+Shift+N");
    assert_eq!(
        b("alt-ctrl-shift-cmd-k").electron(),
        "Meta+Ctrl+Alt+Shift+K"
    );
    assert_eq!(b("Option+Command+i").to_string(), "Meta+Alt+I");
    assert_eq!(b("esc").electron(), "Escape");
    assert_eq!(b("ArrowLeft").electron(), "Left");
    assert_eq!(b("Ctrl+Return").electron(), "Ctrl+Enter");
}

#[test]
fn writes_warp_form() {
    assert_eq!(b("CmdOrCtrl+T").warp(), "cmdorctrl-t");
    // Warp writes a shifted letter in uppercase.
    assert_eq!(b("CmdOrCtrl+Shift+T").warp(), "cmdorctrl-shift-T");
    assert_eq!(b("Meta+Alt+I").warp(), "alt-cmd-i");
    assert_eq!(b("Ctrl+PageDown").warp(), "ctrl-pagedown");
    assert_eq!(b("CmdOrCtrl+Plus").warp(), "cmdorctrl-+");
}

#[test]
fn round_trips_through_both_forms() {
    for s in [
        "CmdOrCtrl+Shift+T",
        "Alt+Left",
        "Ctrl+-",
        "CmdOrCtrl+=",
        "F5",
        "Shift+F12",
        "CmdOrCtrl+,",
        "Escape",
        "Meta+Space",
    ] {
        let binding = b(s);
        assert_eq!(b(&binding.electron()), binding, "electron {s}");
        assert_eq!(b(&binding.warp()), binding, "warp {s}");
    }
}

#[test]
fn separator_keys() {
    assert_eq!(b("Ctrl++").key, Key::parse("Plus").unwrap());
    assert_eq!(b("CmdOrCtrl+Plus"), b("CmdOrCtrl++"));
    assert_eq!(b("cmd--").key.name(), "-");
    assert_eq!(b("Ctrl+-").key.name(), "-");
    assert_eq!(b("cmd-+").key.name(), "Plus");
    assert_eq!(b("-"), Binding::key(Key::parse("-").unwrap()));
    assert_eq!(b("+").key.name(), "Plus");
}

#[test]
fn bad_bindings_say_why() {
    assert_eq!("".parse::<Binding>(), Err(ParseError::Empty));
    assert!(matches!(
        "Ctrl+".parse::<Binding>(),
        Err(ParseError::MissingKey(_))
    ));
    assert!(matches!(
        "cmd-".parse::<Binding>(),
        Err(ParseError::MissingKey(_))
    ));
    assert!(
        matches!("Hyper+K".parse::<Binding>(), Err(ParseError::UnknownModifier(m)) if m == "Hyper")
    );
    assert!(
        matches!("Ctrl+Banana".parse::<Binding>(), Err(ParseError::UnknownKey(k)) if k == "Banana")
    );
    assert!(matches!(
        "Ctrl+F25".parse::<Binding>(),
        Err(ParseError::UnknownKey(_))
    ));
    assert!(matches!("Ctrl++Shift".parse::<Binding>(), Err(_)));
}

#[test]
fn cmd_or_ctrl_resolves_per_platform() {
    let binding = b("CmdOrCtrl+T");
    let mac = binding.on(Platform::Mac);
    assert!(mac.meta && !mac.ctrl);
    let win = binding.on(Platform::Windows);
    assert!(win.ctrl && !win.meta);
    // Spelled differently, same keys on a Mac only.
    assert_eq!(b("Meta+T").on(Platform::Mac), mac);
    assert_ne!(b("Meta+T").on(Platform::Windows), win);
    assert_eq!(b("Ctrl+T").on(Platform::Linux), binding.on(Platform::Linux));
}

#[test]
fn displays_per_platform() {
    assert_eq!(b("CmdOrCtrl+Shift+T").display(Platform::Mac), "⇧⌘T");
    assert_eq!(
        b("CmdOrCtrl+Shift+T").display(Platform::Windows),
        "Ctrl+Shift+T"
    );
    assert_eq!(b("Ctrl+Alt+Shift+Meta+K").display(Platform::Mac), "⌃⌥⇧⌘K");
    assert_eq!(b("Meta+K").display(Platform::Windows), "Win+K");
    assert_eq!(b("Meta+K").display(Platform::Linux), "Super+K");
    assert_eq!(b("CmdOrCtrl+[").display(Platform::Mac), "⌘[");
    assert_eq!(b("Alt+Left").display(Platform::Mac), "⌥←");
    assert_eq!(b("Alt+Left").display(Platform::Linux), "Alt+Left");
    assert_eq!(b("CmdOrCtrl+Plus").display(Platform::Windows), "Ctrl++");
}

#[test]
fn serde_uses_the_string_form() {
    let binding: Binding = serde_json::from_str("\"cmdorctrl-shift-t\"").unwrap();
    assert_eq!(
        serde_json::to_string(&binding).unwrap(),
        "\"CmdOrCtrl+Shift+T\""
    );
    assert!(serde_json::from_str::<Binding>("\"Ctrl+Banana\"").is_err());
}
