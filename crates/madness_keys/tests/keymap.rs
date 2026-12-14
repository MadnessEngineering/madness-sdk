use madness_keys::{ActionDef, Binding, Keymap, Overrides, Platform, Problem};

fn b(s: &str) -> Binding {
    s.parse().unwrap()
}

fn tinkerish() -> Vec<ActionDef> {
    vec![
        ActionDef::shared("new-tab").unwrap(),
        ActionDef::shared("close-tab").unwrap(),
        ActionDef::shared("back").unwrap(),
        ActionDef::new("stop-loading", "Stop", "navigation")
            .with_binding(b("Escape"))
            .with_context("page"),
        ActionDef::shared("close-overlay")
            .unwrap()
            .with_context("dialog"),
    ]
}

#[test]
fn defaults_resolve_per_platform() {
    let (mac, problems) = Keymap::new(tinkerish(), &Overrides::new(), Platform::Mac);
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(mac.display("new-tab").as_deref(), Some("⌘T"));
    assert_eq!(mac.binding("back"), Some(&b("CmdOrCtrl+[")));

    let (win, _) = Keymap::new(tinkerish(), &Overrides::new(), Platform::Windows);
    assert_eq!(win.display("new-tab").as_deref(), Some("Ctrl+T"));
    assert_eq!(win.binding("back"), Some(&b("Alt+Left")));
}

#[test]
fn overrides_apply_unbind_and_reset() {
    let mut overrides = Overrides::new();
    overrides.set("new-tab", Some(b("CmdOrCtrl+Shift+N")));
    overrides.set("close-tab", None);
    let (keymap, problems) = Keymap::new(tinkerish(), &overrides, Platform::Mac);
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(keymap.display("new-tab").as_deref(), Some("⇧⌘N"));
    assert!(keymap.is_overridden("new-tab"));
    assert_eq!(keymap.binding("close-tab"), None);
    assert!(keymap.is_overridden("close-tab"));

    overrides.reset("new-tab");
    let (keymap, _) = Keymap::new(tinkerish(), &overrides, Platform::Mac);
    assert_eq!(keymap.display("new-tab").as_deref(), Some("⌘T"));
    assert!(!keymap.is_overridden("new-tab"));
}

#[test]
fn reserved_overrides_are_refused() {
    let mut overrides = Overrides::new();
    overrides.set("new-tab", Some(b("CmdOrCtrl+Q")));
    overrides.set("close-tab", Some(b("CmdOrCtrl+H")));
    let (keymap, problems) = Keymap::new(tinkerish(), &overrides, Platform::Mac);
    assert_eq!(keymap.binding("new-tab"), Some(&b("CmdOrCtrl+T")));
    assert_eq!(keymap.binding("close-tab"), Some(&b("CmdOrCtrl+W")));
    assert_eq!(problems.len(), 2, "{problems:?}");
    assert!(
        problems
            .iter()
            .all(|p| matches!(p, Problem::Reserved { .. }))
    );

    // Cmd+H is only the Mac's; Ctrl+H is fine on Linux.
    let (linux, problems) = Keymap::new(tinkerish(), &overrides, Platform::Linux);
    assert_eq!(linux.binding("close-tab"), Some(&b("CmdOrCtrl+H")));
    assert!(matches!(&problems[..], [Problem::Reserved { action, .. }] if action == "new-tab"));
}

#[test]
fn conflicts_are_reported_and_kept() {
    let mut overrides = Overrides::new();
    overrides.set("close-tab", Some(b("cmdorctrl-t")));
    let (keymap, problems) = Keymap::new(tinkerish(), &overrides, Platform::Mac);
    assert_eq!(
        problems,
        vec![Problem::Conflict {
            keystroke: "⌘T".into(),
            actions: vec!["new-tab".into(), "close-tab".into()]
        }]
    );
    // The app's order decides who wins the key press.
    let pressed = b("Cmd+T").on(Platform::Mac);
    assert_eq!(
        keymap.action_for(&pressed, "page").map(|a| a.id.as_str()),
        Some("new-tab")
    );
}

#[test]
fn contexts_share_keys_without_conflict() {
    // Escape is stop-loading in "page" and close-overlay in "dialog".
    let (keymap, problems) = Keymap::new(tinkerish(), &Overrides::new(), Platform::Linux);
    assert!(problems.is_empty(), "{problems:?}");
    let escape = b("Escape").on(Platform::Linux);
    assert_eq!(
        keymap.action_for(&escape, "page").map(|a| a.id.as_str()),
        Some("stop-loading")
    );
    assert_eq!(
        keymap.action_for(&escape, "dialog").map(|a| a.id.as_str()),
        Some("close-overlay")
    );
    assert_eq!(keymap.action_for(&escape, "address-bar"), None);
    // A global action is found from any context.
    let new_tab = b("Ctrl+T").on(Platform::Linux);
    assert_eq!(
        keymap.action_for(&new_tab, "dialog").map(|a| a.id.as_str()),
        Some("new-tab")
    );
}

#[test]
fn a_global_action_conflicts_with_any_context() {
    let actions = vec![
        ActionDef::shared("new-tab").unwrap(),
        ActionDef::new("toggle-tree", "Tree", "view")
            .with_binding(b("CmdOrCtrl+T"))
            .with_context("sidebar"),
    ];
    let (_, problems) = Keymap::new(actions, &Overrides::new(), Platform::Windows);
    assert!(
        matches!(&problems[..], [Problem::Conflict { keystroke, .. }] if keystroke == "Ctrl+T")
    );
}

#[test]
fn overrides_file_is_desktops_flat_object() {
    let json = r#"{
        "new-tab": "cmdorctrl-shift-n",
        "close-tab": null,
        "back": "Ctrl+Banana",
        "forward": 7,
        "no-such-action": "F9"
    }"#;
    let (overrides, problems) = Overrides::parse(json).unwrap();
    assert_eq!(
        overrides.get("new-tab"),
        Some(Some(&b("CmdOrCtrl+Shift+N")))
    );
    assert_eq!(overrides.get("close-tab"), Some(None));
    assert_eq!(overrides.get("back"), None);
    assert_eq!(problems.len(), 2, "{problems:?}");

    let (_, problems) = Keymap::new(tinkerish(), &overrides, Platform::Mac);
    assert!(problems.contains(&Problem::UnknownAction {
        action: "no-such-action".into()
    }));

    // Written back in canonical Electron form, sorted by id.
    let written = overrides.to_json();
    assert!(
        written.contains("\"new-tab\": \"CmdOrCtrl+Shift+N\""),
        "{written}"
    );
    assert!(written.contains("\"close-tab\": null"), "{written}");
    let (again, problems) = Overrides::parse(&written).unwrap();
    assert!(problems.is_empty());
    assert_eq!(again, overrides);

    assert!(Overrides::parse("[1, 2]").is_err());
}
