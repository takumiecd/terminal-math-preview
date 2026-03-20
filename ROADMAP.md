# Roadmap

This file is a lightweight memo for future extensions. It is intentionally
short and practical. The goal is to keep `terminal-math-preview` focused on
"live math readability next to AI CLI chat" while leaving room for research
workflows that may matter later.

## Priority next

### Session save

Persist extracted formulas and basic metadata by session so researchers can
return to the same conversation later.

Useful outputs:

- timestamped `session-*.json`
- timestamped `session-*.md`
- stable formula IDs across one captured session

### Jump to context

Let a frozen or selected formula jump back to the exact transcript location
where it appeared.

Possible shapes:

- browser preview deep link
- transcript line anchor
- sidecar action that opens the full preview at the relevant section

### Search and filter

Long technical chats accumulate many formulas quickly. A small search field or
operator filter would make the sidecar useful during longer research sessions.

Examples:

- `integral`
- `loss`
- `O(`
- `\sum`

## Research-oriented extensions

### Formula bundle export

Export selected formulas as a compact bundle for:

- Overleaf
- Markdown notes
- Obsidian
- Slack or email

Possible outputs:

- raw LaTeX
- rendered SVG
- LaTeX plus context

### Formula comparison

Show two formulas side by side to compare revisions during iterative AI
conversations.

This could help when the model proposes a corrected derivation or rewrites a
loss function.

### Citation and note fields

Allow attaching a short manual note to a frozen formula, such as:

- "candidate lemma"
- "probably wrong sign"
- "check with paper section 3.2"

This should stay lightweight and local.

## Platform and integration ideas

### Native sidecar polish

Potential improvements:

- keyboard shortcut customization
- optional resize presets
- optional compact mode with smaller controls

### Better desktop placement

Potential improvements:

- remember per-display position
- snap beside Ghostty more reliably
- optional "follow current Ghostty window" mode on macOS

### More CLI integrations

The core pipeline should stay agent-agnostic. Future launchers may include:

- generic `stdin` capture mode
- wrappers for other AI CLIs
- shell-agnostic startup helpers

## Non-goals for now

These ideas are intentionally not priorities right now:

- true terminal-native LaTeX rendering
- heavy semantic parsing of AI conversations
- cloud sync or shared backend infrastructure
- turning the Ghostty automation into a Ghostty-specific plugin dependency

## Guiding principle

Keep the project useful during live technical work:

- no forced context switch
- low setup friction
- local-first
- fast enough for continuous AI conversation
- clear enough for researchers to trust in the middle of derivations
