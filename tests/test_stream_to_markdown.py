#!/usr/bin/env python3

import json
import os
import subprocess
import tempfile
import time
from pathlib import Path


ROOT = Path(__file__).resolve().parent.parent
SCRIPT = ROOT / "bin" / "stream_to_markdown.py"
PROFILES = ROOT / "profiles"


def run_capture(payload: str, command: str = "demo-command", profile_name: str = "default") -> tuple[str, dict, dict, str]:
    with tempfile.TemporaryDirectory(prefix="terminal-math-preview-") as tmp:
        tmpdir = Path(tmp)
        fifo = tmpdir / "live.pipe"
        preview = tmpdir / "preview.md"
        status = tmpdir / "status.json"
        raw = tmpdir / "raw.log"
        math = tmpdir / "math.json"
        profile = PROFILES / f"{profile_name}.json"

        os.mkfifo(fifo)

        proc = subprocess.Popen(
            [
                "python3",
                str(SCRIPT),
                str(fifo),
                str(preview),
                str(status),
                str(raw),
                str(math),
                str(profile),
                command,
            ]
        )

        time.sleep(0.2)
        with fifo.open("w", encoding="utf-8") as handle:
            handle.write(payload)

        proc.wait(timeout=5)

        return (
            preview.read_text(encoding="utf-8"),
            json.loads(status.read_text(encoding="utf-8")),
            json.loads(math.read_text(encoding="utf-8")),
            raw.read_text(encoding="utf-8"),
        )


def test_basic_capture() -> None:
    payload = "\x1b[31mEuler:\x1b[0m $e^{i\\pi}+1=0$\n\n$$\\int_0^1 x^2 \\, dx = 1/3$$\n"
    text, status_payload, math_payload, raw_text = run_capture(payload)

    assert "Euler: $e^{i\\pi}+1=0$" in text, text
    assert "$$\\int_0^1 x^2 \\, dx = 1/3$$" in text, text
    assert "\x1b[31m" not in text, text
    assert "Session ended." in text, text

    assert status_payload["command"] == ["demo-command"], status_payload
    assert status_payload["profile"] == "default", status_payload
    assert status_payload["math_count"] == 2, status_payload

    assert math_payload["profile"] == "default", math_payload
    assert math_payload["item_count"] == 2, math_payload
    assert math_payload["latest"]["id"] == 2, math_payload
    assert math_payload["latest"]["source"] == "$$\\int_0^1 x^2 \\, dx = 1/3$$", math_payload
    assert math_payload["items"][0]["id"] == 1, math_payload
    assert math_payload["items"][0]["source"] == "$e^{i\\pi}+1=0$", math_payload

    assert "\x1b[31m" in raw_text, raw_text


def test_stable_ids_survive_trimming() -> None:
    payload = "".join(f"${i}$\n" for i in range(1, 23))
    _, status_payload, math_payload, _ = run_capture(payload, command="trim-demo")

    assert status_payload["math_count"] == 20, status_payload
    assert math_payload["item_count"] == 20, math_payload
    assert math_payload["items"][0]["id"] == 3, math_payload
    assert math_payload["items"][0]["source"] == "$3$", math_payload
    assert math_payload["latest"]["id"] == 22, math_payload
    assert math_payload["latest"]["source"] == "$22$", math_payload


def test_noisy_formula_candidates_are_filtered() -> None:
    payload = (
        "\\[\n"
        "  e^{i\\pi} + 1 = 0\n"
        "\\]\n"
        "› Summarize recent commits   gpt-5.4 high · 98% left · ~/Desktop/dev/terminal-math-preview › "
        "\\[    e^{i\\pi} + 1 = 0   gpt-5.4 high · 98% left · ~/Desktop/dev/terminal-math-preview › \\[\n"
        "\\[38;2;137;180;250;49mlim_{x \\to 0} \\frac{\\sin x}{x} = 1\n"
    )
    _, status_payload, math_payload, _ = run_capture(payload, command="noise-demo", profile_name="codex")

    assert status_payload["profile"] == "codex", status_payload
    assert status_payload["math_count"] == 1, status_payload
    assert math_payload["profile"] == "codex", math_payload
    assert math_payload["item_count"] == 1, math_payload
    assert math_payload["latest"]["source"] == "\\[\n  e^{i\\pi} + 1 = 0\n\\]", math_payload


def test_math_feed_tracks_current_screen_only() -> None:
    payload = "Draft: $x$\r\x1b[2KDraft: $x+1$\n"
    _, status_payload, math_payload, _ = run_capture(payload, command="refresh-demo")

    assert status_payload["math_count"] == 1, status_payload
    assert math_payload["item_count"] == 1, math_payload
    assert math_payload["latest"]["source"] == "$x+1$", math_payload
    assert math_payload["items"][0]["context"] == "Draft: $x+1$", math_payload


def test_private_csi_sequences_do_not_crash_parser() -> None:
    payload = "\x1b[?2004hAnswer: $x^2$\x1b[?2004l\n"
    _, status_payload, math_payload, _ = run_capture(payload, command="private-csi-demo")

    assert status_payload["math_count"] == 1, status_payload
    assert math_payload["item_count"] == 1, math_payload
    assert math_payload["latest"]["source"] == "$x^2$", math_payload


def test_codex_plain_bracket_math_is_detected() -> None:
    payload = "Answer:\n  [\n  u_i=\\sum_j w_j x_j \\kappa(\\Delta_{ij})\n  ]\n"
    _, status_payload, math_payload, _ = run_capture(payload, command="codex-bracket-demo", profile_name="codex")

    assert status_payload["math_count"] == 1, status_payload
    assert math_payload["item_count"] == 1, math_payload
    assert math_payload["latest"]["source"] == "\\[\nu_i=\\sum_j w_j x_j \\kappa(\\Delta_{ij})\n\\]", math_payload


def test_codex_inline_plain_bracket_math_is_detected() -> None:
    payload = "[\n  y = x W^\\top + b\n]\n[\n  y = x W^\\top + b\n]\n  [ y = x W^\\top + b ]\n"
    _, status_payload, math_payload, _ = run_capture(payload, command="codex-inline-bracket-demo", profile_name="codex")

    assert status_payload["math_count"] == 3, status_payload
    assert math_payload["item_count"] == 3, math_payload
    assert math_payload["latest"]["source"] == "\\[\ny = x W^\\top + b\n\\]", math_payload


def main() -> int:
    test_basic_capture()
    test_stable_ids_survive_trimming()
    test_noisy_formula_candidates_are_filtered()
    test_math_feed_tracks_current_screen_only()
    test_private_csi_sequences_do_not_crash_parser()
    test_codex_plain_bracket_math_is_detected()
    test_codex_inline_plain_bracket_math_is_detected()
    print("ok")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
