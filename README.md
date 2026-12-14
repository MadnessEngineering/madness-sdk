# madness-sdk

Shared parts for the Madness Interactive apps, so a shortcut or a theme means
the same thing in each of them: Tinker (browser), Shellomancy (terminal),
Madness Desktop, and the rest.

Some of those apps are Rust and some are TypeScript, so what they share first
is **data with a spec** (`spec/`), the way
[MadnessThemes](https://github.com/MadnessEngineering/MadnessThemes) already
shares themes. The Rust crates here read that data; the TypeScript apps read
the same JSON.

## Public by design

This repo is public and MIT. Everything in it is written for it or comes from
another public repo of ours (Tinker, Shellomancy, Madness Desktop, MadnessThemes,
Omnispindle), or from MIT code with its notice kept. Private apps may depend on
the SDK and read the spec; nothing moves the other way: no code, file formats
or internals from a private repo land here. Omnispindle stays the shared
service the apps meet at.

## What's here

| Path | What it is |
|---|---|
| `spec/shared-actions.json` | Actions every app spells the same way (`new-tab`, `open-settings`, `refresh`, …), their default bindings, and the reserved keys no app lets a user take. |
| `spec/*.schema.json` | JSON Schemas for that file and for a user's overrides file. |
| `crates/madness_keys` | Rust: parse and print bindings, resolve them per platform, apply a user's overrides, report reserved keys and conflicts. |

Planned next: `crates/madness_themes` (MadnessThemes palettes and voices,
moving over from Shellomancy).

## Bindings

Shared files use Electron accelerators, written in a fixed order:

```
CmdOrCtrl+Shift+T     CmdOrCtrl+,     Alt+Left     Ctrl+Shift+I     Escape
```

`CmdOrCtrl` is Cmd on a Mac and Ctrl elsewhere. Readers are forgiving: any
modifier order, any letter case, aliases (`Command`, `Option`, `Esc`,
`ArrowLeft`, `Return`), and Warp's dash form (`cmdorctrl-shift-t`, which
Shellomancy's settings use) all parse. Writers produce the canonical form.

A user's overrides file is a flat JSON object, action id to binding, `null` to
unbind. It is the same shape Madness Desktop exports as
`madness-keybindings.json`:

```json
{
  "new-tab": "CmdOrCtrl+Shift+N",
  "close-tab": null
}
```

## Using madness_keys

```toml
[dependencies]
madness_keys = { git = "https://github.com/MadnessEngineering/madness-sdk", rev = "<sha>" }
```

```rust
use madness_keys::{ActionDef, Keymap, Overrides, Platform};

let actions = vec![
    ActionDef::shared("new-tab").unwrap(),
    ActionDef::new("stop-loading", "Stop", "navigation")
        .with_binding("Escape".parse().unwrap())
        .with_context("page"),
];
let (overrides, mut problems) = Overrides::parse(&std::fs::read_to_string(path)?)?;
let (keymap, more) = Keymap::new(actions, &overrides, Platform::current());
problems.extend(more); // bad strings, unknown ids, reserved keys, conflicts

keymap.display("new-tab");        // Some("⌘T") on a Mac, Some("Ctrl+T") elsewhere
keymap.action_for(&pressed, "page");
```

Pin a `rev`: the spec is versioned (`"version": 1`), but this is 0.x and moves
with the apps.

## License

MIT. The binding model follows Warp's `warpui_core` keymap (also MIT); see
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
