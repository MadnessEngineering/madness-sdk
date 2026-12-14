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
