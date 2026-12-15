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
| `crates/madness_themes` | Rust: MadnessThemes compiled in. Palettes (core colours for framing content, and terminal colours) and voices (each app's UI text, `t("shellomancy.…")`). |
| `crates/madness_omnispindle` | Rust: a small client for Omnispindle (todos and lessons) over its public MCP endpoint, with a bearer token. |
| `themes/` | MadnessThemes, as a submodule: the default data for `madness_themes` and its tests. |
| `spec/settings.schema.json`, `spec/settings-fixtures.json` | The settings spec: a registry of an app's settings (type, default, meaning), how layers (local file, remote cache) override it, and the conformance cases every reader runs. |
| `crates/madness_settings` | Rust: load a registry, resolve a setting through layers with where it came from, parse and check values, read and write layer files. |
| `crates/madctl` | The workshop's control CLI. `madctl flags` shows and changes the [claude-prime hooks](https://github.com/MadnessEngineering/crochetomancy)' switches, here or on another machine. |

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

## Using madness_themes

```toml
[dependencies]
# features: the voice sections to compile in (none = palettes only)
madness_themes = { git = "https://github.com/MadnessEngineering/madness-sdk", rev = "<sha>", features = ["shellomancy"] }
```

By default it compiles in this repo's `themes/` (MadnessThemes at a pinned
commit). An app that keeps its own MadnessThemes checkout, to move themes at
its own pace, points the crate at it in `.cargo/config.toml`:

```toml
[env]
MADNESS_THEMES_DIR = { value = "madness-themes", relative = true }
```

```rust
let p = madness_themes::palette("lab-neon").unwrap();
p.core.accent;                 // "#00ff88"
p.core.solid_background();     // a gradient's first stop, as one colour
p.is_light();                  // each palette is light or dark, never both
madness_themes::t("shellomancy.plugin.update"); // active voice, then standard, then the key
```

The tests hold every palette to MadnessThemes' colour rules for the colours
read here: one declared `mode`, which matches what it paints, and text readable
(WCAG AA) on every colour its background passes through.

## Using madness_omnispindle

Omnispindle is the shared service the apps meet at. This client speaks its
public MCP endpoint (JSON-RPC over HTTP, `https://mcp.madnessinteractive.cc/api/mcp/`
by default) with a bearer token: an Omnispindle API key or an Auth0 access
token. It is blocking; from an async app, call it on a blocking thread.

```rust
use madness_omnispindle::{Client, NewTodo};

// OMNISPINDLE_URL (optional) and OMNISPINDLE_TOKEN
let mut omni = Client::from_env().with_client_name("tinker");
let id = omni.add_todo(&NewTodo::new("Gear opens nothing", "tinker").priority("Low").tag("ui"))?;
let open = omni.list_project_todos("tinker", 5)?;
omni.call_tool("add_lesson", serde_json::json!({ "language": "rust", "topic": "…", "lesson_learned": "…" }))?;
```

Check a connection (read-only): `OMNISPINDLE_TOKEN=… cargo run -p madness_omnispindle --example probe tinker`.

## Settings and madctl

An app lists its settings once, in a registry next to the code that reads them
(`spec/README.md`, "Settings spec"). Readers resolve the registry default,
then each layer the app names, lowest first: a local file, then a remote layer
pushed from elsewhere and cached. Settings marked `"remote": false` ignore the
remote layer. The claude-hooks registry is the hooks repo's `flags.json`; its
Python reader runs the same fixtures as `madness_settings`.

```sh
cargo install --path crates/madctl     # → ~/.cargo/bin/madctl

madctl flags                           # every switch: value, source, warnings
madctl flags show session_title        # type, meaning, default, every layer
madctl flags get autocommit            # just the value, for scripts
madctl flags set session_title once    # local: ~/.claude/hooks_config.json
madctl flags unset session_title
madctl flags set autocommit off --device salad   # salad's retained MQTT config
madctl flags --device salad            # defaults + salad's remote layer
madctl flags --json
```

Values are checked against the registry before they're written, and an
unknown key is refused with a suggestion (`--force` writes it anyway).
`--device` reads the device's retained config, changes one key, publishes it
back, and reads it back again to check. If the broker can't be reached it
publishes nothing, because a blind publish would drop that machine's other
remote switches. A local-only switch (the guards) is refused for `--device`.
The broker is found the way the hooks find it: `MADNESS_MQTT_HOST` /
`MADNESS_MQTT_PORT`, then `~/.mad/mqtt.env`. This machine's name is `$DeNa`
(default `macbook`).

Exit codes: 0 ok, 1 something failed (a file, the broker), 2 bad input.

## License

MIT. The binding model follows Warp's `warpui_core` keymap (also MIT); see
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
