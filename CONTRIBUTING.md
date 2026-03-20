# Contributing

## Scope

This project is intentionally small.

Changes should preserve these constraints:

- keep the core workflow terminal-agnostic
- keep `termath` as the single public CLI entrypoint
- avoid adding heavy runtime dependencies
- keep local-first usage working without a build step

## Development

Run the parser smoke test:

```sh
python3 tests/test_stream_to_markdown.py
```

Manual demo:

```sh
./bin/termath preview
./bin/termath run -- python3 -c 'print("$e^{i\\pi}+1=0$")'
```

## Pull requests

- Keep patches focused.
- Update `README.md` when user-facing behavior changes.
- Add or adjust tests when parser behavior changes.
