#!/usr/bin/env python3

import json
import os
import subprocess
import tempfile
import time
from pathlib import Path


ROOT = Path(__file__).resolve().parent.parent
SCRIPT = ROOT / "bin" / "stream_to_markdown.py"


def main() -> int:
    with tempfile.TemporaryDirectory(prefix="terminal-math-preview-") as tmp:
        tmpdir = Path(tmp)
        fifo = tmpdir / "live.pipe"
        preview = tmpdir / "preview.md"
        status = tmpdir / "status.json"
        raw = tmpdir / "raw.log"

        os.mkfifo(fifo)

        proc = subprocess.Popen(
            [
                "python3",
                str(SCRIPT),
                str(fifo),
                str(preview),
                str(status),
                str(raw),
                "demo-command",
            ]
        )

        time.sleep(0.2)
        payload = "\x1b[31mEuler:\x1b[0m $e^{i\\pi}+1=0$\n\n$$\\int_0^1 x^2 \\, dx = 1/3$$\n"
        with fifo.open("w", encoding="utf-8") as handle:
            handle.write(payload)

        proc.wait(timeout=5)

        text = preview.read_text(encoding="utf-8")
        assert "Euler: $e^{i\\pi}+1=0$" in text, text
        assert "$$\\int_0^1 x^2 \\, dx = 1/3$$" in text, text
        assert "\x1b[31m" not in text, text
        assert "Session ended." in text, text

        status_payload = json.loads(status.read_text(encoding="utf-8"))
        assert status_payload["command"] == ["demo-command"], status_payload

        raw_text = raw.read_text(encoding="utf-8")
        assert "\x1b[31m" in raw_text, raw_text

    print("ok")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
