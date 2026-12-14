//! The shared spec is read by the TypeScript apps too, so its rules are
//! checked here rather than trusted.

use std::collections::HashSet;

use madness_keys::spec::{self, SHARED_ACTIONS_JSON};
use madness_keys::{ActionDef, Keymap, Overrides, Platform};

const PLATFORMS: [Platform; 3] = [Platform::Mac, Platform::Windows, Platform::Linux];

#[test]
fn parses() {
    let spec = spec::shared();
    assert_eq!(spec.version, 1);
    assert!(spec.action("new-tab").is_some());
}

#[test]
fn ids_are_unique_kebab_case() {
    let mut seen = HashSet::new();
    for action in &spec::shared().actions {
        assert!(
            seen.insert(action.id.as_str()),
            "duplicate id {}",
            action.id
        );
        let kebab = !action.id.is_empty()
            && action.id.split('-').all(|part| {
                !part.is_empty()
                    && part
                        .chars()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
            });
        assert!(kebab, "{} is not kebab-case", action.id);
    }
}

#[test]
fn bindings_are_written_canonically() {
    // The file is the format's example: every binding in it must already be
    // in the form writers produce.
    let raw: serde_json::Value = serde_json::from_str(SHARED_ACTIONS_JSON).unwrap();
    let mut strings = Vec::new();
    for action in raw["actions"].as_array().unwrap() {
        for field in ["defaultBinding", "darwinDefaultBinding"] {
            if let Some(s) = action[field].as_str() {
                strings.push(s.to_string());
            }
        }
    }
    for reserved in raw["reserved"].as_array().unwrap() {
        strings.push(reserved["binding"].as_str().unwrap().to_string());
    }
    for s in strings {
        let binding: madness_keys::Binding = s.parse().unwrap();
        assert_eq!(binding.electron(), s);
    }
}

#[test]
fn defaults_never_conflict_or_hit_reserved_keys() {
    let spec = spec::shared();
    let actions: Vec<ActionDef> = spec
        .actions
        .iter()
        .map(|a| ActionDef::shared(&a.id).unwrap())
        .collect();
    for platform in PLATFORMS {
        let (keymap, problems) = Keymap::new(actions.clone(), &Overrides::new(), platform);
        assert!(problems.is_empty(), "{platform:?}: {problems:?}");
        for (action, binding) in keymap.actions() {
            if let Some(binding) = binding {
                assert!(
                    spec.reserved_for(binding, platform).is_none(),
                    "{platform:?}: {} defaults to reserved {binding}",
                    action.id
                );
            }
        }
    }
}

#[test]
fn reserved_platform_names_are_electrons() {
    for reserved in &spec::shared().reserved {
        for name in reserved.platforms.iter().flatten() {
            assert!(
                Platform::from_electron_name(name).is_some(),
                "unknown platform {name}"
            );
        }
    }
}

#[test]
fn refresh_and_reopen_follow_the_browsers() {
    // Decided 2026-12-13: refresh is CmdOrCtrl+R, and CmdOrCtrl+Shift+T
    // reopens a closed tab, as in every browser.
    let spec = spec::shared();
    assert_eq!(
        spec.action("refresh")
            .unwrap()
            .default_binding
            .as_ref()
            .unwrap()
            .electron(),
        "CmdOrCtrl+R"
    );
    assert_eq!(
        spec.action("reopen-closed-tab")
            .unwrap()
            .default_binding
            .as_ref()
            .unwrap()
            .electron(),
        "CmdOrCtrl+Shift+T"
    );
}
