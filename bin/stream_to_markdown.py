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
MATH_PATTERNS = [
    (re.compile(r"\$\$[\s\S]+?\$\$"), True),
    (re.compile(r"\\\[[\s\S]+?\\\]"), True),
    (re.compile(r"\\\([\s\S]+?\\\)"), False),
    (re.compile(r"(?<![\\$])\$(?!\$)(?:\\\$|[^$\n])+(?<!\\)\$(?!\$)"), False),
]
ANSI_FRAGMENT_RE = re.compile(r"^\\\[\d{1,3}(;\d{1,3})+")
DEFAULT_MAX_CONTEXT_LENGTH = 180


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


def transcript_body(text: str) -> str:
    marker = "\n\n---\n\n"
    if marker not in text:
        return text
    return text.split(marker, 1)[1]


def load_profile(path: Path) -> dict:
    payload = json.loads(path.read_text(encoding="utf-8"))
    noise_markers = payload.get("noise_markers", [])

    if not isinstance(payload, dict):
        raise ValueError("profile must be a JSON object")
    if not isinstance(noise_markers, list):
        raise ValueError("profile noise_markers must be a JSON array")

    return {
        "name": str(payload.get("name") or path.stem),
        "noise_markers": [str(marker) for marker in noise_markers],
        "max_context_length": int(payload.get("max_context_length", DEFAULT_MAX_CONTEXT_LENGTH)),
    }


def looks_noisy(text: str, profile: dict) -> bool:
    if ANSI_FRAGMENT_RE.match(text):
        return True

    if text.count("\\[") > 1 or text.count("\\]") > 1:
        return True

    if text.count("\\(") > 1 or text.count("\\)") > 1:
        return True

    return any(marker in text for marker in profile["noise_markers"])


def extract_math_items(text: str, profile: dict) -> list[dict]:
    text = transcript_body(text)
    matches = []

    for pattern, display in MATH_PATTERNS:
        for match in pattern.finditer(text):
            source = match.group(0).strip()
            if not source:
                continue

            if looks_noisy(source, profile):
                continue

            line_start = text.rfind("\n", 0, match.start()) + 1
            line_end = text.find("\n", match.end())
            if line_end == -1:
                line_end = len(text)

            context = text[line_start:line_end].strip()
            if not context or looks_noisy(context, profile) or len(context) > profile["max_context_length"]:
                context = source
            matches.append(
                {
                    "source": source,
                    "display": display,
                    "context": context,
                    "offset": match.start(),
                }
            )

    matches.sort(key=lambda item: item["offset"])
    enumerated = [
        {
            "id": index + 1,
            "source": item["source"],
            "display": item["display"],
            "context": item["context"],
        }
        for index, item in enumerate(matches)
    ]
    trimmed = enumerated[-20:]

    return trimmed


def write_math_feed(path: Path, command: list[str], profile: dict, text: str) -> list[dict]:
    items = extract_math_items(text, profile)
    payload = {
        "command": command,
        "profile": profile["name"],
        "updated_at": time.time(),
        "item_count": len(items),
        "latest": items[-1] if items else None,
        "items": items,
    }
    path.write_text(json.dumps(payload, ensure_ascii=True, indent=2) + "\n", encoding="utf-8")
    return items


def write_status(
    path: Path, command: list[str], profile: dict, preview_path: Path, math_path: Path, math_count: int
) -> None:
    payload = {
        "command": command,
        "profile": profile["name"],
        "preview": str(preview_path),
        "math": str(math_path),
        "math_count": math_count,
        "updated_at": time.time(),
    }
    path.write_text(json.dumps(payload, ensure_ascii=True, indent=2) + "\n", encoding="utf-8")


def main() -> int:
    if len(sys.argv) < 7:
        print(
            "usage: stream_to_markdown.py FIFO PREVIEW_MD STATUS_JSON RAW_LOG MATH_JSON PROFILE_JSON COMMAND...",
            file=sys.stderr,
        )
        return 2

    fifo_path = Path(sys.argv[1])
    preview_path = Path(sys.argv[2])
    status_path = Path(sys.argv[3])
    raw_log_path = Path(sys.argv[4])
    math_path = Path(sys.argv[5])
    profile_path = Path(sys.argv[6])
    command = sys.argv[7:]
    profile = load_profile(profile_path)

    preview_path.parent.mkdir(parents=True, exist_ok=True)
    status_path.parent.mkdir(parents=True, exist_ok=True)
    raw_log_path.parent.mkdir(parents=True, exist_ok=True)
    math_path.parent.mkdir(parents=True, exist_ok=True)

    text_state = (
        f"# termath transcript\n\nCommand: `{' '.join(command)}`\n\nProfile: `{profile['name']}`\n\n---\n\n"
    )
    preview_path.write_text(text_state, encoding="utf-8")
    write_status(status_path, command, profile, preview_path, math_path, 0)
    write_math_feed(math_path, command, profile, text_state)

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
            normalized = normalize_text(text_state)
            preview_path.write_text(normalized, encoding="utf-8")
            items = write_math_feed(math_path, command, profile, normalized)
            write_status(status_path, command, profile, preview_path, math_path, len(items))

    if pending_cr:
        newline = text_state.rfind("\n")
        text_state = "" if newline == -1 else text_state[: newline + 1]

    normalized = normalize_text(text_state + "\n\n---\n\nSession ended.\n")
    preview_path.write_text(normalized, encoding="utf-8")
    items = write_math_feed(math_path, command, profile, normalized)
    write_status(status_path, command, profile, preview_path, math_path, len(items))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
