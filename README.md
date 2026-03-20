# terminal-math-preview

`terminal-math-preview` is a small local tool for people who talk to AI coding
agents in a terminal and want LaTeX to become readable immediately, without
switching away from the terminal.

It is optimized for `Ghostty`, but the core workflow is terminal-agnostic:

1. run `codex` or `claude` normally in a real terminal
2. mirror the PTY output into a sanitized Markdown transcript
3. extract the formulas into a sidecar feed
4. render that feed in a browser or a small always-on-top native sidecar window

## Why this exists

Terminal UIs are text-first. AI CLIs often emit useful math, but raw LaTeX is
slow to parse in a live conversation. This project keeps the chat flow in the
terminal while giving you a proper math rendering surface next to it.

For research and engineering use, this is more reliable than betting on
terminal-native LaTeX rendering.

## What it includes

- `bin/start-preview`
  Starts a local HTTP server for the preview UI on `127.0.0.1:8765`.
- `bin/codex-live`
  Runs `codex` under PTY capture and updates the live transcript.
- `bin/claude-live`
  Runs `claude` under PTY capture and updates the live transcript.
- `bin/codex-sidecar`
  Starts the sidecar window and then runs `codex` with live capture.
- `bin/claude-sidecar`
  Starts the sidecar window and then runs `claude` with live capture.
- `bin/demo-live`
  Feeds a short fake AI session so anyone can test the preview without Codex or Claude.
- `bin/demo-sidecar`
  Starts the sidecar and feeds a short fake AI session.
- `bin/start-sidecar`
  Starts the native macOS sidecar shell and ensures the local preview server is running.
- `bin/ghostty-preview-layout`
  macOS helper that opens Ghostty, starts the preview server, launches the AI
  CLI, and opens the browser preview.
- `bin/ghostty-sidecar-layout`
  macOS helper that opens Ghostty and starts a sidecar-first AI session.
- `session/preview.md`
  Sanitized live transcript generated at runtime.
- `session/math.json`
  Extracted formula feed used by the sidecar UI.
- `session/raw.typescript`
  Raw terminal transcript generated at runtime.
- `native/Sidecar.swift`
  Lightweight macOS native shell that hosts the sidecar UI in a floating window.
- `web/`
  Static browser UI that renders Markdown plus MathJax.

## Quick start

If you want the full transcript in a browser:

```sh
./bin/start-preview
```

Open the preview:

```text
http://127.0.0.1:8765/web/
```

If you want the no-context-switch workflow, use the sidecar launchers:

```sh
./bin/codex-sidecar
```

Or:

```sh
./bin/claude-sidecar
```

To test the setup without an AI CLI:

```sh
./bin/demo-sidecar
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

## Ghostty workflow

If you use Ghostty on macOS, this helper opens a new Ghostty session and starts
the sidecar-first workflow:

```sh
./bin/ghostty-sidecar-layout codex
```

Or:

```sh
./bin/ghostty-sidecar-layout claude
```

Or test the layout without an AI CLI:

```sh
./bin/ghostty-sidecar-layout demo
```

The older browser-preview helper is still available:

```sh
./bin/ghostty-preview-layout demo
```

This depends on Ghostty's AppleScript support being available.
Ghostty's AppleScript support was introduced in `1.3.0`.

## Design notes

- The capture path uses `script -F` so the AI CLI stays interactive while the
  transcript is mirrored live.
- The rendering path uses MathJax because it is more tolerant of varied
  AI-generated LaTeX than terminal-native preview plugins.
- The sidecar path keeps formulas visible in a floating window so you do not
  need to switch tabs or desktops while staying in Ghostty.
- Freeze and copy are intentionally scoped to a single formula so they stay
  fast during long technical conversations.

## Future work

For short notes on likely next extensions, see [ROADMAP.md](./ROADMAP.md).

## Current limits

- This is a transcript mirror, not a semantic parser for Codex or Claude
  conversations. Terminal chrome can still leak into the transcript.
- The native sidecar shell is macOS-specific because it is built on AppKit and
  WebKit.
- Ghostty integration is optional automation, not a plugin. The core tool
  should stay standalone and portable.
- The Ghostty helper assumes a macOS install of `Ghostty.app`.
