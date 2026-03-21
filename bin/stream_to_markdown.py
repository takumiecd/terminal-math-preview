#!/usr/bin/env python3

import json
import re
import signal
import sys
import time
from pathlib import Path
from typing import Dict, List, Optional, Tuple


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
PLAIN_BRACKET_BLOCK_RE = re.compile(r"(?ms)(^|\n)(?P<indent>[ \t]*)\[\s*\n(?P<body>.+?)\n(?P=indent)\](?=\n|$)")
PLAIN_BRACKET_INLINE_RE = re.compile(r"(?m)^(?P<indent>[ \t]*)\[(?P<body>[^\n\]]+)\](?=\n|$)")
ANSI_FRAGMENT_RE = re.compile(r"^\\\[\d{1,3}(;\d{1,3})+")
DEFAULT_MAX_CONTEXT_LENGTH = 180


def strip_escapes(chunk: bytes) -> bytes:
    chunk = OSC_RE.sub(b"", chunk)
    chunk = DCS_RE.sub(b"", chunk)
    chunk = CSI_RE.sub(b"", chunk)
    chunk = SINGLE_ESC_RE.sub(b"", chunk)
    return chunk


def apply_terminal_controls(state: str, text: str, pending_cr: bool) -> Tuple[str, bool]:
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


def looks_math_block(text: str) -> bool:
    return bool(re.search(r"(\\[A-Za-z]+|[_^]|=)", text))


def normalize_plain_bracket_body(body: str) -> str:
    lines = []
    for line in body.splitlines():
        stripped = line.strip()
        if stripped.startswith("# ") and looks_math_block(stripped[2:]):
            stripped = stripped[2:]
        lines.append(stripped)
    return "\n".join(lines).strip()


def add_plain_bracket_matches(text: str, profile: dict, matches: List[dict]) -> None:
    for match in PLAIN_BRACKET_BLOCK_RE.finditer(text):
        body = normalize_plain_bracket_body(match.group("body"))
        if not body or looks_noisy(body, profile) or not looks_math_block(body):
            continue

        source = "\\[\n" + body + "\n\\]"
        matches.append(
            {
                "source": source,
                "display": True,
                "context": source,
                "offset": match.start(),
            }
        )

    for match in PLAIN_BRACKET_INLINE_RE.finditer(text):
        body = normalize_plain_bracket_body(match.group("body"))
        if not body or looks_noisy(body, profile) or not looks_math_block(body):
            continue

        source = "\\[\n" + body + "\n\\]"
        matches.append(
            {
                "source": source,
                "display": True,
                "context": source,
                "offset": match.start(),
            }
        )


class TerminalScreen:
    def __init__(self) -> None:
        self.lines: List[List[str]] = [[]]
        self.row = 0
        self.col = 0
        self.pending_escape = ""
        self.saved_cursor: Optional[Tuple[int, int]] = None

    def render_text(self) -> str:
        rendered = ["".join(line).rstrip() for line in self.lines]
        while rendered and not rendered[-1]:
            rendered.pop()
        return "\n".join(rendered)

    def apply(self, chunk: bytes) -> None:
        text = self.pending_escape + chunk.decode("utf-8", errors="ignore")
        self.pending_escape = ""
        index = 0

        while index < len(text):
            ch = text[index]
            if ch == "\x1b":
                sequence, next_index = self._consume_escape(text, index)
                if sequence is None:
                    self.pending_escape = text[index:]
                    break
                self._apply_escape(sequence)
                index = next_index
                continue

            self._apply_char(ch)
            index += 1

    def _consume_escape(self, text: str, start: int) -> Tuple[Optional[str], int]:
        if start + 1 >= len(text):
            return None, start

        marker = text[start + 1]
        if marker == "[":
            index = start + 2
            while index < len(text):
                if "@" <= text[index] <= "~":
                    return text[start : index + 1], index + 1
                index += 1
            return None, start

        if marker in ("]", "P", "^", "_"):
            index = start + 2
            while index < len(text):
                if text[index] == "\x07":
                    return text[start : index + 1], index + 1
                if text[index] == "\x1b" and index + 1 < len(text) and text[index + 1] == "\\":
                    return text[start : index + 2], index + 2
                index += 1
            return None, start

        return text[start : start + 2], start + 2

    def _apply_escape(self, sequence: str) -> None:
        if sequence.startswith("\x1b["):
            self._apply_csi(sequence[2:-1], sequence[-1])
            return

        if sequence in ("\x1b7", "\x1b[s"):
            self.saved_cursor = (self.row, self.col)
            return

        if sequence in ("\x1b8", "\x1b[u") and self.saved_cursor is not None:
            self.row, self.col = self.saved_cursor
            self._ensure_position()

    def _apply_csi(self, params_text: str, final: str) -> None:
        params = self._parse_csi_params(params_text)
        amount = self._csi_param(params, default=1)

        if final == "A":
            self.row = max(0, self.row - amount)
        elif final == "B":
            self.row += amount
        elif final == "C":
            self.col += amount
        elif final == "D":
            self.col = max(0, self.col - amount)
        elif final == "E":
            self.row += amount
            self.col = 0
        elif final == "F":
            self.row = max(0, self.row - amount)
            self.col = 0
        elif final == "G":
            self.col = max(0, self._csi_param(params, default=1) - 1)
        elif final in ("H", "f"):
            row = self._csi_param(params, index=0, default=1) - 1
            col = self._csi_param(params, index=1, default=1) - 1
            self.row = max(0, row)
            self.col = max(0, col)
        elif final == "J":
            self._erase_in_display(self._csi_param(params, default=0, zero_is_default=False))
        elif final == "K":
            self._erase_in_line(self._csi_param(params, default=0, zero_is_default=False))
        elif final == "@":
            self._insert_blank_chars(amount)
        elif final == "P":
            self._delete_chars(amount)
        elif final == "X":
            self._erase_chars(amount)
        elif final == "L":
            self._insert_lines(amount)
        elif final == "M":
            self._delete_lines(amount)

        self._ensure_position()

    @staticmethod
    def _parse_csi_params(params_text: str) -> List[int]:
        if not params_text:
            return []

        params = []
        for part in params_text.split(";"):
            normalized = part.lstrip("<=>?")
            if ":" in normalized:
                normalized = normalized.split(":", 1)[0]

            if not normalized:
                params.append(0)
                continue

            match = re.search(r"\d+", normalized)
            params.append(int(match.group(0)) if match else 0)

        return params

    @staticmethod
    def _csi_param(params: List[int], index: int = 0, default: int = 1, zero_is_default: bool = True) -> int:
        if index >= len(params):
            return default

        value = params[index]
        if zero_is_default and value == 0:
            return default
        return value

    def _ensure_position(self) -> None:
        while len(self.lines) <= self.row:
            self.lines.append([])

    def _current_line(self) -> List[str]:
        self._ensure_position()
        return self.lines[self.row]

    def _apply_char(self, ch: str) -> None:
        if ch == "\n":
            self.row += 1
            self.col = 0
            self._ensure_position()
            return
        if ch == "\r":
            self.col = 0
            return
        if ch == "\b":
            self.col = max(0, self.col - 1)
            return
        if ch == "\t":
            spaces = 8 - (self.col % 8)
            for _ in range(spaces):
                self._write_char(" ")
            return
        if ch in ("\x00", "\x07", "\x0b", "\x0c"):
            return
        if ord(ch) < 32:
            return

        self._write_char(ch)

    def _write_char(self, ch: str) -> None:
        line = self._current_line()
        while len(line) < self.col:
            line.append(" ")
        if self.col == len(line):
            line.append(ch)
        else:
            line[self.col] = ch
        self.col += 1

    def _erase_in_line(self, mode: int) -> None:
        line = self._current_line()
        if mode == 1:
            limit = min(self.col + 1, len(line))
            for index in range(limit):
                line[index] = " "
            return
        if mode == 2:
            self.lines[self.row] = []
            return
        del line[self.col :]

    def _erase_in_display(self, mode: int) -> None:
        self._ensure_position()
        if mode == 1:
            for row in range(self.row):
                self.lines[row] = []
            self._erase_in_line(1)
            return
        if mode == 2:
            self.lines = [[]]
            self.row = 0
            self.col = 0
            return

        self._erase_in_line(0)
        del self.lines[self.row + 1 :]

    def _insert_blank_chars(self, amount: int) -> None:
        line = self._current_line()
        while len(line) < self.col:
            line.append(" ")
        line[self.col : self.col] = [" "] * amount

    def _delete_chars(self, amount: int) -> None:
        line = self._current_line()
        del line[self.col : self.col + amount]

    def _erase_chars(self, amount: int) -> None:
        line = self._current_line()
        limit = min(len(line), self.col + amount)
        for index in range(self.col, limit):
            line[index] = " "

    def _insert_lines(self, amount: int) -> None:
        self._ensure_position()
        for _ in range(amount):
            self.lines.insert(self.row, [])

    def _delete_lines(self, amount: int) -> None:
        self._ensure_position()
        del self.lines[self.row : self.row + amount]
        if not self.lines:
            self.lines = [[]]
            self.row = 0
        else:
            self.row = min(self.row, len(self.lines) - 1)


def extract_math_matches(text: str, profile: dict) -> List[dict]:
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

    add_plain_bracket_matches(text, profile, matches)

    matches.sort(key=lambda item: item["offset"])
    return [
        {
            "source": item["source"],
            "display": item["display"],
            "context": item["context"],
        }
        for item in matches
    ]


def assign_math_ids(items: List[dict], previous_items: List[dict], next_id: int) -> Tuple[List[dict], int]:
    buckets: Dict[Tuple[str, bool, str], List[int]] = {}
    for item in previous_items:
        key = (item["source"], item["display"], item["context"])
        buckets.setdefault(key, []).append(item["id"])

    seen: Dict[Tuple[str, bool, str], int] = {}
    assigned = []
    for item in items:
        key = (item["source"], item["display"], item["context"])
        occurrence = seen.get(key, 0)
        seen[key] = occurrence + 1

        bucket = buckets.get(key, [])
        if occurrence < len(bucket):
            item_id = bucket[occurrence]
        else:
            item_id = next_id
            next_id += 1

        assigned.append(
            {
                "id": item_id,
                "source": item["source"],
                "display": item["display"],
                "context": item["context"],
            }
        )

    return assigned, next_id


def write_math_feed(
    path: Path, command: List[str], profile: dict, text: str, previous_items: List[dict], next_id: int
) -> Tuple[List[dict], List[dict], int]:
    all_items, next_id = assign_math_ids(extract_math_matches(text, profile), previous_items, next_id)
    items = all_items[-20:]
    payload = {
        "command": command,
        "profile": profile["name"],
        "updated_at": time.time(),
        "item_count": len(items),
        "latest": items[-1] if items else None,
        "items": items,
    }
    path.write_text(json.dumps(payload, ensure_ascii=True, indent=2) + "\n", encoding="utf-8")
    return items, all_items, next_id


def write_status(
    path: Path, command: List[str], profile: dict, preview_path: Path, math_path: Path, math_count: int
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
    screen = TerminalScreen()
    math_items: List[dict] = []
    next_math_id = 1
    _, math_items, next_math_id = write_math_feed(math_path, command, profile, screen.render_text(), math_items, next_math_id)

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
            screen.apply(chunk)
            normalized = normalize_text(text_state)
            preview_path.write_text(normalized, encoding="utf-8")
            items, math_items, next_math_id = write_math_feed(
                math_path,
                command,
                profile,
                screen.render_text(),
                math_items,
                next_math_id,
            )
            write_status(status_path, command, profile, preview_path, math_path, len(items))

    if pending_cr:
        newline = text_state.rfind("\n")
        text_state = "" if newline == -1 else text_state[: newline + 1]

    normalized = normalize_text(text_state + "\n\n---\n\nSession ended.\n")
    preview_path.write_text(normalized, encoding="utf-8")
    items, math_items, next_math_id = write_math_feed(
        math_path,
        command,
        profile,
        screen.render_text(),
        math_items,
        next_math_id,
    )
    write_status(status_path, command, profile, preview_path, math_path, len(items))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
