#!/usr/bin/env python3

import json
import os
import subprocess
import tempfile
from pathlib import Path
from typing import Optional


ROOT = Path(__file__).resolve().parent.parent
TERMATH = ROOT / "bin" / "termath"


def run_termath(*args: str, env: Optional[dict] = None) -> subprocess.CompletedProcess[str]:
    command = ["zsh", str(TERMATH), *args]
    return subprocess.run(command, check=True, text=True, capture_output=True, env=env)


def test_profiles_commands() -> None:
    result = run_termath("profiles", "list")
    profiles = [line.strip() for line in result.stdout.splitlines() if line.strip()]

    assert profiles == ["claude", "codex", "default"], profiles

    shown = run_termath("profiles", "show", "default")
    payload = json.loads(shown.stdout)
    assert payload["name"] == "default", payload


def test_run_writes_session_outputs() -> None:
    with tempfile.TemporaryDirectory(prefix="termath-cli-") as tmp:
        session_dir = Path(tmp) / "session"
        env = os.environ.copy()
        env["TERMATH_SESSION_DIR"] = str(session_dir)

        run_termath(
            "run",
            "--profile",
            "default",
            "--",
            "python3",
            "-c",
            'print("$e^{i\\\\pi}+1=0$")',
            env=env,
        )

        preview = (session_dir / "preview.md").read_text(encoding="utf-8")
        status = json.loads((session_dir / "status.json").read_text(encoding="utf-8"))
        math = json.loads((session_dir / "math.json").read_text(encoding="utf-8"))

        assert "Profile: `default`" in preview, preview
        assert status["profile"] == "default", status
        assert math["profile"] == "default", math
        assert math["item_count"] == 1, math
        assert math["latest"]["source"] == "$e^{i\\pi}+1=0$", math


def main() -> int:
    test_profiles_commands()
    test_run_writes_session_outputs()
    print("ok")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
