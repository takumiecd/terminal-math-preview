use std::cmp::Ordering;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::json::{
    parse_bool_field, parse_f64_field, parse_i64_field, parse_string_array_field,
    parse_string_field, stringify_string, stringify_string_array,
};

#[derive(Clone, Debug)]
pub struct SessionEntry {
    pub id: String,
    pub path: String,
    pub profile: String,
    pub command: Vec<String>,
    pub math_count: i64,
    pub updated_at: f64,
    pub running: bool,
    pub ended_at: Option<f64>,
}

#[derive(Clone, Debug)]
pub struct IndexPayload {
    pub updated_at: f64,
    pub session_count: usize,
    pub active_session: Option<String>,
    pub latest_session: Option<String>,
    pub sessions: Vec<SessionEntry>,
}

pub fn now_secs() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|value| value.as_secs_f64())
        .unwrap_or(0.0)
}

fn is_pid_running(pid_text: &str) -> bool {
    let pid = match pid_text.trim().parse::<i32>() {
        Ok(value) if value > 0 => value,
        _ => return false,
    };

    Command::new("kill")
        .arg("-0")
        .arg(pid.to_string())
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}

pub fn cleanup_stale_window_pid_files(root: &Path) {
    let windows_dir = root.join("windows");
    let Ok(entries) = fs::read_dir(&windows_dir) else {
        return;
    };

    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|value| value.to_str()) != Some("pid") {
            continue;
        }
        let Ok(contents) = fs::read_to_string(&path) else {
            continue;
        };
        if is_pid_running(&contents) {
            continue;
        }
        let _ = fs::remove_file(path);
    }
}

fn load_session_payload(status_path: &Path) -> Option<SessionEntry> {
    let text = fs::read_to_string(status_path).ok()?;
    let session_id = parse_string_field(&text, "session_id")
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| {
            status_path
                .parent()
                .and_then(|value| value.file_name())
                .and_then(|value| value.to_str())
                .unwrap_or("default")
                .to_string()
        });
    let updated_at = parse_f64_field(&text, "updated_at").unwrap_or_else(|| {
        status_path
            .metadata()
            .ok()
            .and_then(|meta| meta.modified().ok())
            .and_then(|modified| modified.duration_since(UNIX_EPOCH).ok())
            .map(|duration| duration.as_secs_f64())
            .unwrap_or(0.0)
    });
    let command = parse_string_array_field(&text, "command").unwrap_or_default();
    let running = parse_bool_field(&text, "running").unwrap_or(false);
    let ended_at = parse_f64_field(&text, "ended_at");

    Some(SessionEntry {
        id: session_id,
        path: status_path.parent()?.display().to_string(),
        profile: parse_string_field(&text, "profile").unwrap_or_else(|| "default".to_string()),
        command,
        math_count: parse_i64_field(&text, "math_count").unwrap_or(0),
        updated_at,
        running,
        ended_at,
    })
}

pub fn collect_sessions(root: &Path) -> Vec<SessionEntry> {
    let mut sessions = Vec::new();
    let managed_dir = root.join("sessions");

    if managed_dir.is_dir() {
        if let Ok(entries) = fs::read_dir(managed_dir) {
            for entry in entries.flatten() {
                let status_path = entry.path().join("status.json");
                if !status_path.is_file() {
                    continue;
                }
                if let Some(payload) = load_session_payload(&status_path) {
                    sessions.push(payload);
                }
            }
        }
    } else {
        let legacy_status = root.join("status.json");
        if legacy_status.is_file() {
            if let Some(payload) = load_session_payload(&legacy_status) {
                sessions.push(payload);
            }
        }
    }

    sessions.sort_by(|left, right| {
        right
            .updated_at
            .partial_cmp(&left.updated_at)
            .unwrap_or(Ordering::Equal)
            .then_with(|| right.id.cmp(&left.id))
    });
    sessions
}

pub fn index_payload(root: &Path) -> IndexPayload {
    cleanup_stale_window_pid_files(root);
    let sessions = collect_sessions(root);
    let active_session = sessions
        .iter()
        .find(|session| session.running)
        .map(|session| session.id.clone());
    let latest_session = sessions.first().map(|session| session.id.clone());

    IndexPayload {
        updated_at: now_secs(),
        session_count: sessions.len(),
        active_session,
        latest_session,
        sessions,
    }
}

fn stringify_session(session: &SessionEntry, indent: &str) -> String {
    let ended_at = session
        .ended_at
        .map(|value| value.to_string())
        .unwrap_or_else(|| "null".to_string());
    format!(
        "{{\n{indent}  \"id\": {},\n{indent}  \"path\": {},\n{indent}  \"profile\": {},\n{indent}  \"command\": {},\n{indent}  \"math_count\": {},\n{indent}  \"updated_at\": {},\n{indent}  \"running\": {},\n{indent}  \"ended_at\": {}\n{indent}}}",
        stringify_string(&session.id),
        stringify_string(&session.path),
        stringify_string(&session.profile),
        stringify_string_array(&session.command),
        session.math_count,
        session.updated_at,
        if session.running { "true" } else { "false" },
        ended_at,
    )
}

fn stringify_index(payload: &IndexPayload) -> String {
    let active = payload
        .active_session
        .as_ref()
        .map(|value| stringify_string(value))
        .unwrap_or_else(|| "null".to_string());
    let latest = payload
        .latest_session
        .as_ref()
        .map(|value| stringify_string(value))
        .unwrap_or_else(|| "null".to_string());
    let mut sessions = String::new();
    for (index, session) in payload.sessions.iter().enumerate() {
        if index > 0 {
            sessions.push_str(",\n");
        }
        sessions.push_str("    ");
        sessions.push_str(&stringify_session(session, "    "));
    }

    format!(
        "{{\n  \"updated_at\": {},\n  \"session_count\": {},\n  \"active_session\": {},\n  \"latest_session\": {},\n  \"sessions\": [\n{}\n  ]\n}}\n",
        payload.updated_at,
        payload.session_count,
        active,
        latest,
        sessions
    )
}

pub fn write_index(root: &Path) -> io::Result<IndexPayload> {
    fs::create_dir_all(root)?;
    let payload = index_payload(root);
    fs::write(root.join("index.json"), stringify_index(&payload))?;
    Ok(payload)
}

pub fn refresh(root: &Path) -> io::Result<i32> {
    let payload = write_index(root)?;
    print!("{}", stringify_index(&payload).trim_end());
    Ok(0)
}

pub fn resolve(root: &Path, selector: &str) -> io::Result<i32> {
    let payload = write_index(root)?;
    if payload.sessions.is_empty() {
        return Ok(1);
    }

    let resolved = match selector {
        "" | "latest" | "auto" => payload.active_session.or(payload.latest_session),
        "active" => payload.active_session,
        specific => payload
            .sessions
            .iter()
            .find(|session| session.id == specific)
            .map(|session| session.id.clone()),
    };

    if let Some(value) = resolved {
        println!("{value}");
        Ok(0)
    } else {
        Ok(1)
    }
}

pub fn list(root: &Path) -> io::Result<i32> {
    let payload = write_index(root)?;
    if payload.sessions.is_empty() {
        println!("No sessions.");
        return Ok(0);
    }

    let now = now_secs();
    for session in &payload.sessions {
        let state = if session.running { "running" } else { "ended" };
        let age = (now - session.updated_at).max(0.0) as i64;
        let command = if session.command.is_empty() {
            "-".to_string()
        } else {
            session.command.join(" ")
        };
        println!(
            "{}\t{}\t{}\tmath={}\tupdated={}s ago\t{}",
            session.id, state, session.profile, session.math_count, age, command
        );
    }
    Ok(0)
}

pub fn clean(root: &Path) -> io::Result<i32> {
    let payload = write_index(root)?;
    let mut removed = 0;
    for session in &payload.sessions {
        if session.running {
            continue;
        }
        let path = PathBuf::from(&session.path);
        if !path.exists() {
            continue;
        }
        let _ = fs::remove_dir_all(&path);
        removed += 1;
    }
    let _ = write_index(root)?;
    println!("Removed {removed} ended session(s).");
    Ok(0)
}

pub fn compat_main(args: &[String]) -> i32 {
    if args.is_empty() {
        eprintln!("usage: session_manager.py refresh|list|clean ROOT | resolve ROOT [selector]");
        return 2;
    }

    match args[0].as_str() {
        "refresh" if args.len() == 2 => refresh(Path::new(&args[1])),
        "list" if args.len() == 2 => list(Path::new(&args[1])),
        "clean" if args.len() == 2 => clean(Path::new(&args[1])),
        "resolve" if args.len() >= 2 => {
            let selector = args.get(2).map(String::as_str).unwrap_or("latest");
            resolve(Path::new(&args[1]), selector)
        }
        _ => {
            eprintln!(
                "usage: session_manager.py refresh|list|clean ROOT | resolve ROOT [selector]"
            );
            return 2;
        }
    }
    .unwrap_or(1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_root(name: &str) -> PathBuf {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|value| value.as_nanos())
            .unwrap_or(0);
        let path = std::env::temp_dir().join(format!("termath-{name}-{unique}"));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        path
    }

    fn write_status(root: &Path, session_id: &str, updated_at: i64, running: bool) {
        let path = root.join("sessions").join(session_id);
        fs::create_dir_all(&path).unwrap();
        fs::write(
            path.join("status.json"),
            format!(
                "{{\n  \"session_id\": \"{session_id}\",\n  \"command\": [\"demo\"],\n  \"profile\": \"default\",\n  \"math_count\": 1,\n  \"updated_at\": {updated_at},\n  \"running\": {},\n  \"ended_at\": null\n}}\n",
                if running { "true" } else { "false" }
            ),
        )
        .unwrap();
    }

    #[test]
    fn collect_sessions_sorts_latest_first() {
        let root = temp_root("session-sort");
        write_status(&root, "alpha", 10, false);
        write_status(&root, "beta", 20, false);

        let sessions = collect_sessions(&root);
        assert_eq!(sessions.len(), 2);
        assert_eq!(sessions[0].id, "beta");
        assert_eq!(sessions[1].id, "alpha");

        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn index_payload_prefers_active_session() {
        let root = temp_root("session-active");
        write_status(&root, "alpha", 10, false);
        write_status(&root, "beta", 20, true);

        let index = index_payload(&root);
        assert_eq!(index.latest_session.as_deref(), Some("beta"));
        assert_eq!(index.active_session.as_deref(), Some("beta"));

        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn clean_removes_only_ended_sessions() {
        let root = temp_root("session-clean");
        write_status(&root, "alpha", 10, false);
        write_status(&root, "beta", 20, true);

        clean(&root).unwrap();
        assert!(!root.join("sessions/alpha").exists());
        assert!(root.join("sessions/beta").exists());

        let _ = fs::remove_dir_all(root);
    }
}
