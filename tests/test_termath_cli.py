#!/usr/bin/env python3

import json
import os
import socket
import stat
import subprocess
import tempfile
from pathlib import Path
from typing import Optional


ROOT = Path(__file__).resolve().parent.parent
TERMATH = ROOT / "bin" / "termath"


def run_termath(*args: str, env: Optional[dict] = None) -> subprocess.CompletedProcess[str]:
    command = ["zsh", str(TERMATH), *args]
    return subprocess.run(command, check=True, text=True, capture_output=True, env=env)


def free_port() -> int:
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as sock:
        try:
            sock.bind(("127.0.0.1", 0))
        except PermissionError:
            raise RuntimeError("socket-bind-unavailable")
        return int(sock.getsockname()[1])


def make_named_command(directory: Path, name: str, body: str) -> Path:
    command_path = directory / name
    command_path.write_text(f"#!/bin/sh\n{body}\n", encoding="utf-8")
    command_path.chmod(command_path.stat().st_mode | stat.S_IXUSR)
    return command_path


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
        assert status["session_id"] == "default", status
        assert status["profile"] == "default", status
        assert status["running"] is False, status
        assert math["profile"] == "default", math
        assert math["item_count"] == 1, math
        assert math["latest"]["source"] == "$e^{i\\pi}+1=0$", math


def test_run_uses_matching_profile_name_implicitly() -> None:
    with tempfile.TemporaryDirectory(prefix="termath-auto-profile-") as tmp:
        tmpdir = Path(tmp)
        session_dir = tmpdir / "session"
        make_named_command(tmpdir, "codex", "printf '%s\\n' '$e^{i\\\\pi}+1=0$'")

        env = os.environ.copy()
        env["TERMATH_SESSION_DIR"] = str(session_dir)
        env["PATH"] = f"{tmpdir}:{env['PATH']}"

        run_termath("run", "--", "codex", env=env)

        status = json.loads((session_dir / "status.json").read_text(encoding="utf-8"))
        math = json.loads((session_dir / "math.json").read_text(encoding="utf-8"))

        assert status["profile"] == "codex", status
        assert math["profile"] == "codex", math
        assert math["item_count"] == 1, math


def test_attach_preview_none_writes_session_outputs() -> None:
    try:
        port = free_port()
    except RuntimeError as error:
        if str(error) == "socket-bind-unavailable":
            return
        raise

    with tempfile.TemporaryDirectory(prefix="termath-attach-") as tmp:
        session_dir = Path(tmp) / "session"
        env = os.environ.copy()
        env["TERMATH_SESSION_DIR"] = str(session_dir)

        run_termath(
            "attach",
            "--surface",
            "preview",
            "--port",
            str(port),
            "--open",
            "none",
            "--profile",
            "default",
            "--",
            "python3",
            "-c",
            'print("$\\sum_{n=1}^{\\infty} 1/n^2 = \\pi^2/6$")',
            env=env,
        )

        preview = (session_dir / "preview.md").read_text(encoding="utf-8")
        status = json.loads((session_dir / "status.json").read_text(encoding="utf-8"))
        math = json.loads((session_dir / "math.json").read_text(encoding="utf-8"))

        assert status["profile"] == "default", status
        assert math["item_count"] == 1, math
        assert "$\\sum_{n=1}^{\\infty} 1/n^2 = \\pi^2/6$" in preview, preview


def test_attach_uses_matching_profile_name_implicitly() -> None:
    try:
        port = free_port()
    except RuntimeError as error:
        if str(error) == "socket-bind-unavailable":
            return
        raise

    with tempfile.TemporaryDirectory(prefix="termath-attach-auto-profile-") as tmp:
        tmpdir = Path(tmp)
        session_dir = tmpdir / "session"
        make_named_command(tmpdir, "codex", "printf '%s\\n' '$\\\\int_0^1 x^2 \\\\, dx = 1/3$'")

        env = os.environ.copy()
        env["TERMATH_SESSION_DIR"] = str(session_dir)
        env["PATH"] = f"{tmpdir}:{env['PATH']}"

        run_termath(
            "attach",
            "--surface",
            "preview",
            "--port",
            str(port),
            "--open",
            "none",
            "--",
            "codex",
            env=env,
        )

        status = json.loads((session_dir / "status.json").read_text(encoding="utf-8"))
        math = json.loads((session_dir / "math.json").read_text(encoding="utf-8"))

        assert status["profile"] == "codex", status
        assert math["profile"] == "codex", math
        assert math["item_count"] == 1, math


def test_attach_sidecar_none_writes_session_outputs() -> None:
    try:
        port = free_port()
    except RuntimeError as error:
        if str(error) == "socket-bind-unavailable":
            return
        raise

    with tempfile.TemporaryDirectory(prefix="termath-attach-sidecar-") as tmp:
        session_dir = Path(tmp) / "session"
        env = os.environ.copy()
        env["TERMATH_SESSION_DIR"] = str(session_dir)

        run_termath(
            "attach",
            "--surface",
            "sidecar",
            "--port",
            str(port),
            "--open",
            "none",
            "--profile",
            "default",
            "--",
            "python3",
            "-c",
            'print("$\\frac{d}{dx}\\sin x = \\cos x$")',
            env=env,
        )

        status = json.loads((session_dir / "status.json").read_text(encoding="utf-8"))
        math = json.loads((session_dir / "math.json").read_text(encoding="utf-8"))

        assert status["profile"] == "default", status
        assert math["item_count"] == 1, math
        assert math["latest"]["source"] == "$\\frac{d}{dx}\\sin x = \\cos x$", math


def test_managed_sessions_store_outputs_in_separate_directories() -> None:
    with tempfile.TemporaryDirectory(prefix="termath-managed-sessions-") as tmp:
        session_root = Path(tmp) / "session-root"
        env = os.environ.copy()
        env.pop("TERMATH_SESSION_DIR", None)
        env["TERMATH_SESSION_ROOT"] = str(session_root)

        run_termath(
            "run",
            "--session",
            "alpha",
            "--profile",
            "default",
            "--",
            "python3",
            "-c",
            'print("$x^2$")',
            env=env,
        )
        run_termath(
            "run",
            "--session",
            "beta",
            "--profile",
            "default",
            "--",
            "python3",
            "-c",
            'print("$y^2$")',
            env=env,
        )

        alpha_math = json.loads((session_root / "sessions" / "alpha" / "math.json").read_text(encoding="utf-8"))
        beta_math = json.loads((session_root / "sessions" / "beta" / "math.json").read_text(encoding="utf-8"))
        index = json.loads((session_root / "index.json").read_text(encoding="utf-8"))

        assert alpha_math["latest"]["source"] == "$x^2$", alpha_math
        assert beta_math["latest"]["source"] == "$y^2$", beta_math
        assert index["session_count"] == 2, index
        assert index["latest_session"] == "beta", index
        assert {session["id"] for session in index["sessions"]} == {"alpha", "beta"}, index


def test_sessions_clean_removes_ended_managed_sessions() -> None:
    with tempfile.TemporaryDirectory(prefix="termath-session-clean-") as tmp:
        session_root = Path(tmp) / "session-root"
        env = os.environ.copy()
        env.pop("TERMATH_SESSION_DIR", None)
        env["TERMATH_SESSION_ROOT"] = str(session_root)

        run_termath(
            "run",
            "--session",
            "alpha",
            "--profile",
            "default",
            "--",
            "python3",
            "-c",
            'print("$x$")',
            env=env,
        )

        cleaned = run_termath("sessions", "clean", env=env)

        assert "Removed 1 ended session(s)." in cleaned.stdout, cleaned.stdout
        assert not (session_root / "sessions" / "alpha").exists()
        index = json.loads((session_root / "index.json").read_text(encoding="utf-8"))
        assert index["session_count"] == 0, index


def test_preview_reuses_existing_termath_server() -> None:
    try:
        port = free_port()
    except RuntimeError as error:
        if str(error) == "socket-bind-unavailable":
            return
        raise
    server = subprocess.Popen(
        ["python3", "-m", "http.server", str(port), "--bind", "127.0.0.1", "--directory", str(ROOT)],
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    try:
        result = run_termath("preview", "--port", str(port), "--open", "none")
        assert f"Preview already available at http://127.0.0.1:{port}/web/" in result.stdout, result.stdout
    finally:
        server.terminate()
        server.wait(timeout=5)


def test_preview_fails_when_port_belongs_to_other_process() -> None:
    with tempfile.TemporaryDirectory(prefix="termath-other-server-") as tmp:
        try:
            port = free_port()
        except RuntimeError as error:
            if str(error) == "socket-bind-unavailable":
                return
            raise
        server = subprocess.Popen(
            ["python3", "-m", "http.server", str(port), "--bind", "127.0.0.1", "--directory", tmp],
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )
        try:
            result = subprocess.run(
                ["zsh", str(TERMATH), "preview", "--port", str(port), "--open", "none"],
                text=True,
                capture_output=True,
            )
            assert result.returncode == 1, result.returncode
            assert f"Port {port} is already in use by another process." in result.stderr, result.stderr
        finally:
            server.terminate()
            server.wait(timeout=5)


def test_preview_rejects_unknown_open_mode() -> None:
    result = subprocess.run(
        ["zsh", str(TERMATH), "preview", "--open", "weird-mode"],
        text=True,
        capture_output=True,
    )
    assert result.returncode == 2, result.returncode
    assert "Unknown preview open mode: weird-mode" in result.stderr, result.stderr


def test_sidecar_rejects_unknown_open_mode() -> None:
    result = subprocess.run(
        ["zsh", str(TERMATH), "sidecar", "--open", "weird-mode"],
        text=True,
        capture_output=True,
    )
    assert result.returncode == 2, result.returncode
    assert "Unknown sidecar open mode: weird-mode" in result.stderr, result.stderr


def test_attach_rejects_unknown_surface() -> None:
    result = subprocess.run(
        ["zsh", str(TERMATH), "attach", "--surface", "weird-surface", "--", "python3", "-c", "print(1)"],
        text=True,
        capture_output=True,
    )
    assert result.returncode == 2, result.returncode
    assert "Unknown attach surface: weird-surface" in result.stderr, result.stderr


def main() -> int:
    test_profiles_commands()
    test_run_writes_session_outputs()
    test_run_uses_matching_profile_name_implicitly()
    test_attach_preview_none_writes_session_outputs()
    test_attach_uses_matching_profile_name_implicitly()
    test_attach_sidecar_none_writes_session_outputs()
    test_managed_sessions_store_outputs_in_separate_directories()
    test_sessions_clean_removes_ended_managed_sessions()
    test_preview_reuses_existing_termath_server()
    test_preview_fails_when_port_belongs_to_other_process()
    test_preview_rejects_unknown_open_mode()
    test_sidecar_rejects_unknown_open_mode()
    test_attach_rejects_unknown_surface()
    print("ok")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
