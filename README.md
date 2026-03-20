# terminal-math-preview

`terminal-math-preview` is a small local tool for people who talk to AI coding
agents in a terminal and want LaTeX to become readable immediately.

It is optimized for `Ghostty`, but the core workflow is terminal-agnostic:

1. run `codex` or `claude` normally in a real terminal
2. mirror the PTY output into a sanitized Markdown transcript
3. render that transcript in a browser with MathJax
4. keep a separate panel of detected equations for quick scanning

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
- `bin/demo-live`
  Feeds a short fake AI session so anyone can test the preview without Codex or Claude.
- `bin/ghostty-preview-layout`
  macOS helper that opens Ghostty, starts the preview server, launches the AI
  CLI, and opens the browser preview.
- `session/preview.md`
  Sanitized live transcript generated at runtime.
- `session/raw.typescript`
  Raw terminal transcript generated at runtime.
- `web/`
  Static browser UI that renders Markdown plus MathJax.

## Quick start

Start the preview server:

```sh
./bin/start-preview
```

Open the preview:

```text
http://127.0.0.1:8765/web/
```

In another terminal:

```sh
./bin/codex-live
```

Or:

```sh
./bin/claude-live
```

To test the setup without an AI CLI:

```sh
./bin/demo-live
```

## Ghostty workflow

If you use Ghostty on macOS, this helper opens a two-terminal layout and the
browser preview:

```sh
./bin/ghostty-preview-layout codex
```

Or:

```sh
./bin/ghostty-preview-layout claude
```

Or test the layout without an AI CLI:

```sh
./bin/ghostty-preview-layout demo
```

This depends on Ghostty's AppleScript support being available.
Ghostty's AppleScript support was introduced in `1.3.0`.

## Design notes

- The capture path uses `script -F` so the AI CLI stays interactive while the
  transcript is mirrored live.
- The rendering path is browser-based because MathJax is more tolerant of
  varied AI-generated LaTeX than terminal-native preview plugins.
- The UI shows both the rendered transcript and a math-only panel so formulas
  are easy to find during long conversations.

## Current limits

- This is a transcript mirror, not a semantic parser for Codex or Claude
  conversations. Terminal chrome can still leak into the transcript.
- Ghostty integration is optional automation, not a plugin. The core tool
  should stay standalone and portable.
- The Ghostty helper assumes a macOS install of `Ghostty.app`.
