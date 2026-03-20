#!/usr/bin/env python3

import json
import re
import signal
import sys
import time
from pathlib import Path


CSI_RE = re.compile(rb"\x1b\[[0-?]*[ -/]*[@-~]")
OSC_RE = re.compile(rb"\x1b\].*?(?:\x07|\x1b\\)", re.DOTALL)
DCS_RE = re.compile(rb"\x1bP.*?\x1b\\", re.DOTALL)
SINGLE_ESC_RE = re.compile(rb"\x1b[@-Z\\-_]")


def strip_escapes(chunk: bytes) -> bytes:
    chunk = OSC_RE.sub(b"", chunk)
    chunk = DCS_RE.sub(b"", chunk)
    chunk = CSI_RE.sub(b"", chunk)
    chunk = SINGLE_ESC_RE.sub(b"", chunk)
    return chunk


def apply_terminal_controls(state: str, text: str, pending_cr: bool) -> tuple[str, bool]:
    for ch in text:
        if pending_cr:
            if ch == "\n":
                state += "\n"
                pending_cr = False
                continue
            newline = state.rfind("\n")
            state = "" if newline == -1 else state[: newline + 1]
            pending_cr = False

        if ch == "\r":
            pending_cr = True
            continue
        if ch == "\b":
            state = state[:-1]
            continue
        if ch in ("\x00", "\x07", "\x0b", "\x0c"):
            continue
        if ord(ch) < 32 and ch not in ("\n", "\t"):
            continue
        state += ch
    return state, pending_cr


def normalize_text(text: str) -> str:
    text = text.replace("\r\n", "\n")
    text = re.sub(r"\n{3,}", "\n\n", text)
    return text


def write_status(path: Path, command: list[str], preview_path: Path) -> None:
    payload = {
        "command": command,
        "preview": str(preview_path),
        "updated_at": time.time(),
    }
    path.write_text(json.dumps(payload, ensure_ascii=True, indent=2) + "\n", encoding="utf-8")


def main() -> int:
    if len(sys.argv) < 5:
        print("usage: stream_to_markdown.py FIFO PREVIEW_MD STATUS_JSON RAW_LOG COMMAND...", file=sys.stderr)
        return 2

    fifo_path = Path(sys.argv[1])
    preview_path = Path(sys.argv[2])
    status_path = Path(sys.argv[3])
    raw_log_path = Path(sys.argv[4])
    command = sys.argv[5:]

    preview_path.parent.mkdir(parents=True, exist_ok=True)
    status_path.parent.mkdir(parents=True, exist_ok=True)
    raw_log_path.parent.mkdir(parents=True, exist_ok=True)

    text_state = f"# Live AI Transcript\n\nCommand: `{' '.join(command)}`\n\n---\n\n"
    preview_path.write_text(text_state, encoding="utf-8")
    write_status(status_path, command, preview_path)

    running = True
    pending_cr = False

    def _stop(_signum, _frame):
        nonlocal running
        running = False

    signal.signal(signal.SIGTERM, _stop)
    signal.signal(signal.SIGINT, _stop)

    with fifo_path.open("rb", buffering=0) as fifo, raw_log_path.open("ab") as raw_log:
        while running:
            chunk = fifo.read(4096)
            if not chunk:
                break

            raw_log.write(chunk)
            raw_log.flush()

            cleaned = strip_escapes(chunk)
            decoded = cleaned.decode("utf-8", errors="ignore")
            text_state, pending_cr = apply_terminal_controls(text_state, decoded, pending_cr)
            preview_path.write_text(normalize_text(text_state), encoding="utf-8")
            write_status(status_path, command, preview_path)

    if pending_cr:
        newline = text_state.rfind("\n")
        text_state = "" if newline == -1 else text_state[: newline + 1]

    preview_path.write_text(normalize_text(text_state + "\n\n---\n\nSession ended.\n"), encoding="utf-8")
    write_status(status_path, command, preview_path)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
