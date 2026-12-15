# Keybinding spec, version 1

## shared-actions.json

- `actions[]`: `id` (kebab-case), `label`, `category` (`navigation`, `view`,
  `edit`, `actions`, `settings`, `misc`), `defaultBinding` (binding or `null`
  for unbound), optional `darwinDefaultBinding` (the Mac's own default when it
  differs; `null` unbinds it there). The field names match Madness Desktop's
  `ActionDefinition`.
- `reserved[]`: `binding`, `reason`, optional `platforms` (`darwin`, `win32`,
  `linux`; absent means all). A user override onto one of these is refused.

An app that has a shared action uses the shared id and default unless it has a
reason not to. Its own actions keep its own ids.

Decided 2026-12-13: `refresh` is `CmdOrCtrl+R`, and `CmdOrCtrl+Shift+T` is
`reopen-closed-tab`, as in browsers.

## Overrides file

A flat object of action id to binding string or `null` (unbind). Leaving an
id out means "use the default". Madness Desktop's `madness-keybindings.json`
export is this format. Where an app keeps it:

| App | File |
|---|---|
| Tinker | `~/.tinker/keybindings.json` (planned) |
| Madness Desktop | localStorage `hotkey-overrides`; export/import as `madness-keybindings.json` |

## Binding strings

Canonical (what writers produce): `CmdOrCtrl`, `Meta`, `Ctrl`, `Alt`, `Shift`
in that order, joined by `+`, then one key. Keys: `A`–`Z`, `0`–`9`,
`F1`–`F24`, `Plus`, `Space`, `Tab`, `Backspace`, `Delete`, `Insert`, `Enter`,
`Escape`, `Up`, `Down`, `Left`, `Right`, `Home`, `End`, `PageUp`, `PageDown`,
and `` - = , . / ; ' ` [ ] \ ``.

Readers also accept any modifier order and case, the aliases `Cmd`, `Command`,
`Super` (all Meta), `Control`, `Option`, `Opt`, `CommandOrControl`, `Esc`,
`Return`, `Del`, `ArrowUp`/`ArrowDown`/`ArrowLeft`/`ArrowRight`, and Warp's
dash form (`cmdorctrl-shift-t`, `cmd--` for minus).

Two bindings conflict on a platform when they mean the same keys there:
`CmdOrCtrl+T` and `Meta+T` conflict on a Mac but not on Windows.

# Settings spec, version 1

How a Madness app or tool declares its settings and reads them, so one CLI
(`madctl`) can show and change any of them and every app answers "where did
this value come from" the same way.

## Registry (`settings.schema.json`)

One JSON file per app or tool: `name`, optional `description`, and `settings`,
an object of key (`snake_case`) to definition, in display order:

- `type`: `bool`, `enum`, `string` or `integer`.
- `default`: the value when no layer names the setting. Matches `type`; for an
  enum, one of `choices`.
- `choices`: an enum's allowed values (enum only).
- `description`, optional `group` (display grouping).
- `remote` (default `true`): `false` pins the setting to local layers.

The registry lives with the code that reads the settings, because that code
owns them. The claude-hooks registry is `flags.json` in the hooks repo.

## Layers

An app reads a setting from its registry default, then from each layer it
names, lowest first. A layer is a flat JSON object of key to value, and is
`local` (a file on this machine) or `remote` (pushed from elsewhere, e.g. a
retained MQTT message, cached on disk). The highest layer that names the key
wins. Further:

- `null` in a layer means "not set here".
- A remote layer is skipped for a `remote: false` setting. Readers that report
  provenance list the skipped value as ignored.
- A key the registry doesn't list resolves the same way, from the caller's
  default, with remote allowed.
- Values are taken as written. Checking is the writer's job: a writer parses
  input against the type (`parse`), and a tool that shows settings flags a
  stored value that fails `check`. A reader never swaps in another value.
- A layer is only ever written by its own writer. In particular, a remote
  layer is never merged into a local file: that loses provenance and makes
  "unset" impossible.

Provenance, for tools: the value, its source (`default` or a layer name), the
lower layers it overrode, and the values it ignored.

## Parsing input (writers)

- `bool`: `true`/`on`/`yes`/`1` and `false`/`off`/`no`/`0`, any case.
- `enum`: one of `choices`, any case; the stored value is the choice as
  spelled in the registry.
- `integer`: an optional `-` and digits.
- `string`: as given.

`settings-fixtures.json` holds the conformance cases (`resolve`, `parse`,
`check`) every reader and writer runs.
