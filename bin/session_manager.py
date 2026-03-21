#!/usr/bin/env python3

import argparse
import json
import os
import shutil
import sys
import time
from pathlib import Path
from typing import Dict, List, Optional


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(prog="session_manager.py")
    subparsers = parser.add_subparsers(dest="command", required=True)

    for name in ("refresh", "list", "clean"):
        command = subparsers.add_parser(name)
        command.add_argument("root")

    resolve = subparsers.add_parser("resolve")
    resolve.add_argument("root")
    resolve.add_argument("selector", nargs="?", default="latest")

    return parser.parse_args()


def is_pid_running(pid: object) -> bool:
    try:
        normalized = int(pid)
    except (TypeError, ValueError):
        return False

    if normalized <= 0:
        return False

    try:
        os.kill(normalized, 0)
    except ProcessLookupError:
        return False
    except PermissionError:
        return True
    except OSError:
        return False

    return True


def cleanup_stale_window_pid_files(root: Path) -> None:
    windows_dir = root / "windows"
    if not windows_dir.is_dir():
        return

    for pid_file in windows_dir.glob("*.pid"):
        try:
            pid_text = pid_file.read_text(encoding="utf-8").strip()
        except OSError:
            continue

        if is_pid_running(pid_text):
            continue

        try:
            pid_file.unlink()
        except OSError:
            continue


def load_session_payload(status_path: Path) -> Optional[Dict[str, object]]:
    try:
        payload = json.loads(status_path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError):
        return None

    if not isinstance(payload, dict):
        return None

    session_id = payload.get("session_id")
    if not isinstance(session_id, str) or not session_id:
        session_id = status_path.parent.name

    updated_at = payload.get("updated_at")
    if not isinstance(updated_at, (int, float)):
        updated_at = status_path.stat().st_mtime

    command = payload.get("command")
    if not isinstance(command, list):
        command = []

    running = bool(payload.get("running", False))
    ended_at = payload.get("ended_at")
    if not isinstance(ended_at, (int, float)):
        ended_at = None

    return {
        "id": session_id,
        "path": str(status_path.parent),
        "profile": str(payload.get("profile", "default")),
        "command": [str(part) for part in command],
        "math_count": int(payload.get("math_count", 0)),
        "updated_at": float(updated_at),
        "running": running,
        "ended_at": float(ended_at) if ended_at is not None else None,
    }


def collect_sessions(root: Path) -> List[Dict[str, object]]:
    sessions: List[Dict[str, object]] = []
    managed_sessions_dir = root / "sessions"

    if managed_sessions_dir.is_dir():
        for status_path in managed_sessions_dir.glob("*/status.json"):
            payload = load_session_payload(status_path)
            if payload is not None:
                sessions.append(payload)
    else:
        legacy_status = root / "status.json"
        if legacy_status.is_file():
            payload = load_session_payload(legacy_status)
            if payload is not None:
                sessions.append(payload)

    sessions.sort(key=lambda item: (item["updated_at"], item["id"]), reverse=True)
    return sessions


def index_payload(root: Path) -> Dict[str, object]:
    cleanup_stale_window_pid_files(root)
    sessions = collect_sessions(root)
    running_sessions = [session for session in sessions if session["running"]]
    active_session = running_sessions[0]["id"] if running_sessions else None
    latest_session = sessions[0]["id"] if sessions else None

    return {
        "updated_at": time.time(),
        "session_count": len(sessions),
        "active_session": active_session,
        "latest_session": latest_session,
        "sessions": sessions,
    }


def write_index(root: Path) -> Dict[str, object]:
    root.mkdir(parents=True, exist_ok=True)
    payload = index_payload(root)
    (root / "index.json").write_text(json.dumps(payload, ensure_ascii=True, indent=2) + "\n", encoding="utf-8")
    return payload


def command_refresh(root: Path) -> int:
    payload = write_index(root)
    print(json.dumps(payload, ensure_ascii=True))
    return 0


def command_resolve(root: Path, selector: str) -> int:
    payload = write_index(root)
    sessions = payload["sessions"]
    if not sessions:
        return 1

    if selector in ("latest", "auto", ""):
        resolved = payload.get("active_session") or payload.get("latest_session")
    elif selector == "active":
        resolved = payload.get("active_session")
    else:
        resolved = selector if any(session["id"] == selector for session in sessions) else None

    if not resolved:
        return 1

    print(resolved)
    return 0


def command_list(root: Path) -> int:
    payload = write_index(root)
    sessions = payload["sessions"]
    if not sessions:
        print("No sessions.")
        return 0

    now = time.time()
    for session in sessions:
        state = "running" if session["running"] else "ended"
        age_seconds = max(0, int(now - float(session["updated_at"])))
        command = " ".join(session["command"]) or "-"
        print(
            f"{session['id']}\t{state}\t{session['profile']}\tmath={session['math_count']}\tupdated={age_seconds}s ago\t{command}"
        )
    return 0


def command_clean(root: Path) -> int:
    payload = write_index(root)
    removed = 0

    for session in payload["sessions"]:
        if session["running"]:
            continue

        session_path = Path(str(session["path"]))
        if not session_path.exists():
            continue

        shutil.rmtree(session_path, ignore_errors=True)
        removed += 1

    write_index(root)
    print(f"Removed {removed} ended session(s).")
    return 0


def main() -> int:
    args = parse_args()
    root = Path(args.root)

    if args.command == "refresh":
        return command_refresh(root)
    if args.command == "resolve":
        return command_resolve(root, args.selector)
    if args.command == "list":
        return command_list(root)
    if args.command == "clean":
        return command_clean(root)

    print(f"Unknown command: {args.command}", file=sys.stderr)
    return 2


if __name__ == "__main__":
    raise SystemExit(main())
