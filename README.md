# terminal-math-preview

`terminal-math-preview` is the repository. The public CLI is `termath`.

`termath` wraps terminal-based AI tools, captures their live PTY output, turns
LaTeX into a readable math feed, and renders that feed in either a browser
preview or a native macOS window.

## Why this exists

Terminal UIs are text-first. AI CLIs often emit useful math, but raw LaTeX is
slow to parse during a live conversation. `termath` keeps the chat flow in the
terminal while giving you a proper math rendering surface next to it.

## CLI overview

- `termath attach --surface <sidecar|preview> --profile <name> -- <command> [args...]`
  Starts a display surface and the wrapped command together. If the command name matches a built-in profile such as `codex`, that profile is used automatically.
- `termath preview`
  Starts the local browser preview server on `127.0.0.1:8765`.
- `termath sidecar`
  Starts the native macOS sidecar window and ensures the preview server is available.
- `termath run --profile <name> -- <command> [args...]`
  Wraps an AI CLI or any other command in PTY capture and updates the live transcript. If the command name matches a built-in profile such as `codex`, that profile is used automatically.
- `termath profiles list`
  Lists built-in profiles.
- `termath profiles show <name>`
  Prints the profile JSON for inspection.

Built-in profiles:

- `default`
  Conservative generic cleanup.
- `codex`
  Adds Codex-specific transcript noise filtering.
- `claude`
  Reserved for Claude-specific cleanup without changing the generic defaults.

## Quick start

The shortest daily workflow is:

```sh
./bin/termath attach -- codex
```

If you want the full preview instead of the math-only sidecar:

```sh
./bin/termath attach --surface preview -- codex
```

If you want the math-only sidecar but prefer the browser surface:

```sh
./bin/termath attach --surface sidecar --open browser --profile codex -- codex
```

You can still start the preview separately. By default this opens a native macOS window:

```sh
./bin/termath preview
```

If you want the browser explicitly:

```sh
./bin/termath preview --open browser
```

If you only want the server without opening anything:

```sh
./bin/termath preview --open none
```

Then run a wrapped command:

```sh
./bin/termath run -- codex
```

If you want the math-only sidecar:

```sh
./bin/termath sidecar
```

If you want the sidecar surface in the browser instead:

```sh
./bin/termath sidecar --open browser
```

If you only want the sidecar feed server without opening anything:

```sh
./bin/termath sidecar --open none
```

Then, in your terminal:

```sh
./bin/termath run -- codex
```

Generic command example:

```sh
./bin/termath run -- python3 -c 'print("$e^{i\\pi}+1=0$")'
```

## Sidecar controls

- Click any formula row to select it.
- `f`
  Freeze or unfreeze the selected formula.
- `y`
  Copy the selected formula's LaTeX.
- `c`
  Copy the selected formula's context line.
- `↑` / `↓`
  Move the selection through the visible formula list.
- Row actions
  Each formula row exposes `Freeze`, `LaTeX`, and `Context` buttons.

## Design notes

- The capture path uses `script -F` so the wrapped CLI stays interactive while
  the transcript is mirrored live.
- The parser is profile-driven, so transcript cleanup rules can vary by tool
  without changing the sidecar or web UI.
- The rendering path uses MathJax because it is more tolerant of varied
  AI-generated LaTeX than terminal-native preview plugins.
- The native window host is a local macOS shell around the same browser-based UI.

## Future work

For short notes on likely next extensions, see [ROADMAP.md](./ROADMAP.md).

## Current limits

- This is a transcript mirror, not a semantic parser for AI conversations.
- The native sidecar shell is macOS-specific because it is built on AppKit and
  WebKit.
- Built-in profiles are intentionally small and conservative in v1.
