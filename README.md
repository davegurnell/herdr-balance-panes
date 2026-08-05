<div align="center">

# herdr-balance-panes

**Evenly size panes in the current Herdr tab — tmux `select-layout -E` for Herdr.**

![Herdr plugin](https://img.shields.io/badge/herdr-plugin-2f81f7?style=for-the-badge)
![Rust](https://img.shields.io/badge/Rust-2024-b7410e?style=for-the-badge&logo=rust&logoColor=white)
![Nix](https://img.shields.io/badge/Nix-dev_shell-5277c3?style=for-the-badge&logo=nixos&logoColor=white)

`prefix+E` -> export the active tab layout -> rebalance split ratios by leaf weight.

</div>

---

## Why This Exists

Herdr has split, resize mode, zoom, and swap. It does not ship tmux's
`select-layout -E` (evenly size panes without rearranging them). Upstream is not
taking contributions for that, so this plugin covers the gap through the public
socket API:

| Step | API |
| --- | --- |
| Read | `layout.export` |
| Write | `layout.set_split_ratio` for each unbalanced split |

Topology is preserved. Live PTYs and scrollback stay put. Ratios are set from
leaf counts so each pane gets equal area along its split axis (same idea as
tmux).

## Install

```bash
herdr plugin install willfish/herdr-balance-panes
```

Add a keybinding to Herdr:

```toml
[[keys.command]]
key = "prefix+E"
type = "plugin_action"
command = "willfish.herdr-balance-panes.even"
description = "evenly size panes"
```

Reload the running Herdr server after editing `config.toml`:

```bash
herdr server reload-config
```

<details>
<summary><strong>Local development install</strong></summary>

```bash
cargo build --release
herdr plugin link ~/Repositories/herdr-balance-panes
herdr plugin action invoke willfish.herdr-balance-panes.even
```

</details>

## Requirements

| Tool | Used for |
| --- | --- |
| `herdr` ≥ 0.7.0 | Socket API (`layout.export`, `layout.set_split_ratio`). |
| `cargo` + `rustc` | Building from source during plugin install or local development. |

## Development

This repository ships a Nix dev shell and a single check script:

```bash
direnv allow
scripts/check
```

`scripts/check` runs:

- `cargo fmt --check`
- `cargo clippy --all-targets -- -D warnings`
- `cargo test`
- `cargo build --release`
- shell integration tests against a stub Unix-socket API
- `shellcheck`
- `bash -n`

The test suite does not mutate a real Herdr session.

## Publishing

Herdr's marketplace indexes public repositories with the `herdr-plugin` topic
automatically.

Recommended GitHub topics:

```text
herdr-plugin
herdr
rust
tmux
terminal
```

## Troubleshooting

<details>
<summary><strong>Nothing happens</strong></summary>

If panes are already balanced (or there is only one pane), the action exits
successfully without API writes. Unbalance a split first and try again.

</details>

<details>
<summary><strong>failed to connect to Herdr socket</strong></summary>

The plugin talks to the running Herdr server. Start Herdr first. When Herdr
launches the action it injects `HERDR_SOCKET_PATH`; outside that context the
default is `~/.config/herdr/herdr.sock`.

</details>
