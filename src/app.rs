use std::env;
use std::fs::{self, OpenOptions};
use std::io::{self, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::parser;
use crate::profile::load_profile;
use crate::session;

pub fn main() -> i32 {
    let context = Context::from_env();
    let args: Vec<String> = env::args().skip(1).collect();
    dispatch(&context, &args).unwrap_or(1)
}

fn dispatch(context: &Context, args: &[String]) -> io::Result<i32> {
    if args.is_empty() {
        usage();
        return Ok(2);
    }

    match args[0].as_str() {
        "__stream-to-markdown" => Ok(parser::compat_main(&args[1..])),
        "__session-manager" => Ok(session::compat_main(&args[1..])),
        "__serve-static" => serve_static_compat_main(&args[1..]),
        "attach" => attach_command(context, &args[1..]),
        "run" => run_command(context, &args[1..], None),
        "preview" => preview_command(context, &args[1..]),
        "sidecar" => sidecar_command(context, &args[1..]),
        "profiles" => profiles_command(context, &args[1..]),
        "sessions" => sessions_command(context, &args[1..]),
        _ => {
            usage();
            Ok(2)
        }
    }
}

#[derive(Clone)]
struct Context {
    root: PathBuf,
    profiles_dir: PathBuf,
    build_dir: PathBuf,
    module_cache: PathBuf,
    window_bin: PathBuf,
    session_root: PathBuf,
    explicit_session_dir: Option<PathBuf>,
    default_port: u16,
}

impl Context {
    fn from_env() -> Self {
        let root = env::var_os("TERMATH_ROOT")
            .map(PathBuf::from)
            .unwrap_or_else(|| env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
        let build_dir = root.join(".build");
        let session_root = env::var_os("TERMATH_SESSION_ROOT")
            .map(PathBuf::from)
            .unwrap_or_else(|| root.join("session"));

        Self {
            profiles_dir: root.join("profiles"),
            module_cache: build_dir.join("module-cache"),
            window_bin: build_dir.join("termath-window"),
            root,
            build_dir,
            session_root,
            explicit_session_dir: env::var_os("TERMATH_SESSION_DIR").map(PathBuf::from),
            default_port: env::var("TERMATH_PORT")
                .ok()
                .and_then(|value| value.parse::<u16>().ok())
                .unwrap_or(8765),
        }
    }
}

fn usage() {
    eprintln!(
        "usage:\n  termath attach [--surface sidecar|preview] [--profile NAME] [--session ID] [--port PORT] [--theme system|dark|light] [--open window|browser|none] -- COMMAND [args...]\n  termath run [--profile NAME] [--session ID] -- COMMAND [args...]\n  termath sidecar [--session ID|latest|active] [--port PORT] [--open window|browser|none] [--theme system|dark|light]\n  termath preview [--session ID|latest|active] [--port PORT] [--open window|browser|none] [--theme system|dark|light]\n  termath profiles list\n  termath profiles show NAME\n  termath sessions list\n  termath sessions clean"
    );
}

fn validate_session_id(session_id: &str) -> io::Result<()> {
    if session_id.is_empty()
        || !session_id
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-'))
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("Invalid session id: {session_id}"),
        ));
    }
    Ok(())
}

fn create_session_id(command_name: &str) -> String {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|value| value.as_secs())
        .unwrap_or(0);
    let base = Path::new(command_name)
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or("session")
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-') {
                ch.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect::<String>();
    let base = if base.is_empty() {
        "session".to_string()
    } else {
        base
    };
    format!("{base}-{stamp}-{}-{}", std::process::id(), stamp % 100_000)
}

fn profile_name_for_command(context: &Context, command_name: &str) -> String {
    let candidate = Path::new(command_name)
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or(command_name);
    if context
        .profiles_dir
        .join(format!("{candidate}.json"))
        .is_file()
    {
        candidate.to_string()
    } else {
        "default".to_string()
    }
}

fn profile_path_for(context: &Context, profile_name: &str) -> io::Result<PathBuf> {
    let input = PathBuf::from(profile_name);
    if input.is_file() {
        return Ok(input);
    }
    let candidate = context.profiles_dir.join(format!("{profile_name}.json"));
    if candidate.is_file() {
        Ok(candidate)
    } else {
        Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!("Unknown profile: {profile_name}"),
        ))
    }
}

fn ensure_session_dir(context: &Context, active_session_dir: Option<&Path>) -> io::Result<()> {
    if let Some(path) = active_session_dir {
        fs::create_dir_all(path)?;
        return Ok(());
    }
    if let Some(path) = &context.explicit_session_dir {
        fs::create_dir_all(path)?;
        return Ok(());
    }
    fs::create_dir_all(context.session_root.join("sessions"))?;
    fs::create_dir_all(context.session_root.join("windows"))?;
    Ok(())
}

fn session_data_dir_for(context: &Context, session_id: &str) -> PathBuf {
    if let Some(path) = &context.explicit_session_dir {
        if session_id.is_empty() || session_id == "default" {
            return path.clone();
        }
        return path.join(session_id);
    }
    context.session_root.join("sessions").join(session_id)
}

fn session_manager_root(context: &Context) -> PathBuf {
    context
        .explicit_session_dir
        .clone()
        .unwrap_or_else(|| context.session_root.clone())
}

fn window_pid_file_for(
    context: &Context,
    kind: &str,
    session_id: Option<&str>,
) -> io::Result<PathBuf> {
    if let Some(path) = &context.explicit_session_dir {
        return Ok(match session_id {
            Some(value) if !value.is_empty() => path.join(format!("{kind}-{value}.pid")),
            _ => path.join(format!("{kind}.pid")),
        });
    }
    fs::create_dir_all(context.session_root.join("windows"))?;
    Ok(match session_id {
        Some(value) if !value.is_empty() => context
            .session_root
            .join("windows")
            .join(format!("{kind}-{value}.pid")),
        _ => context
            .session_root
            .join("windows")
            .join(format!("{kind}.pid")),
    })
}

fn server_url_for(port: u16) -> String {
    format!("http://127.0.0.1:{port}/web/")
}

fn build_web_url(port: u16, mode: &str, theme: &str, session_id: &str) -> String {
    let mut url = server_url_for(port);
    let mut separator = "?";
    if mode == "sidecar" {
        url.push_str(separator);
        url.push_str("mode=sidecar");
        separator = "&";
    }
    if !theme.is_empty() {
        url.push_str(separator);
        url.push_str("theme=");
        url.push_str(theme);
        separator = "&";
    }
    if !session_id.is_empty() {
        url.push_str(separator);
        url.push_str("session=");
        url.push_str(session_id);
    }
    url
}

fn sidecar_url_for(port: u16, theme: &str, session_id: &str) -> String {
    build_web_url(port, "sidecar", theme, session_id)
}

fn preview_url_for(port: u16, theme: &str, session_id: &str) -> String {
    build_web_url(port, "full", theme, session_id)
}

fn preview_server_responds(port: u16) -> bool {
    let Ok(mut stream) = TcpStream::connect(("127.0.0.1", port)) else {
        return false;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
    let _ = stream.write_all(b"GET /web/ HTTP/1.0\r\nHost: 127.0.0.1\r\n\r\n");
    let mut response = String::new();
    let _ = stream.read_to_string(&mut response);
    response.starts_with("HTTP/1.0 200") || response.starts_with("HTTP/1.1 200")
}

fn port_is_listening(port: u16) -> bool {
    TcpStream::connect(("127.0.0.1", port)).is_ok()
}

fn port_is_free(port: u16) -> bool {
    TcpListener::bind(("127.0.0.1", port)).is_ok()
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct StaticRoots {
    web_root: PathBuf,
    session_root: PathBuf,
}

impl StaticRoots {
    fn from_paths(root: &Path, session_root: &Path) -> Self {
        Self {
            web_root: root.join("web"),
            session_root: session_root.to_path_buf(),
        }
    }
}

fn serve_static_compat_main(args: &[String]) -> io::Result<i32> {
    if args.len() != 2 && args.len() != 3 {
        eprintln!("usage: termath __serve-static PORT ROOT [SESSION_ROOT]");
        return Ok(2);
    }
    let port = args[0]
        .parse::<u16>()
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "invalid port"))?;
    let root = Path::new(&args[1]);
    let session_root = args
        .get(2)
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join("session"));
    let static_roots = StaticRoots::from_paths(root, &session_root);
    serve_static_forever(port, &static_roots)?;
    Ok(0)
}

fn serve_static_forever(port: u16, roots: &StaticRoots) -> io::Result<()> {
    let listener = TcpListener::bind(("127.0.0.1", port))?;
    for stream in listener.incoming() {
        match stream {
            Ok(mut stream) => {
                let _ = handle_static_request(&mut stream, roots);
            }
            Err(error) => {
                eprintln!("{error}");
            }
        }
    }
    Ok(())
}

fn handle_static_request(stream: &mut TcpStream, roots: &StaticRoots) -> io::Result<()> {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(1)));
    let mut buffer = [0_u8; 8192];
    let bytes_read = stream.read(&mut buffer)?;
    if bytes_read == 0 {
        return Ok(());
    }
    let request = String::from_utf8_lossy(&buffer[..bytes_read]);
    let mut lines = request.lines();
    let first_line = lines.next().unwrap_or("");
    let mut parts = first_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let raw_target = parts.next().unwrap_or("/");
    if method != "GET" && method != "HEAD" {
        return write_http_response(
            stream,
            "405 Method Not Allowed",
            "text/plain; charset=utf-8",
            if method == "HEAD" {
                None
            } else {
                Some(b"Method Not Allowed".as_slice())
            },
        );
    }

    let Some(path) = resolve_static_path(roots, raw_target) else {
        return write_http_response(
            stream,
            "404 Not Found",
            "text/plain; charset=utf-8",
            if method == "HEAD" {
                None
            } else {
                Some(b"Not Found".as_slice())
            },
        );
    };

    let contents = match fs::read(&path) {
        Ok(value) => value,
        Err(_) => {
            return write_http_response(
                stream,
                "404 Not Found",
                "text/plain; charset=utf-8",
                if method == "HEAD" {
                    None
                } else {
                    Some(b"Not Found".as_slice())
                },
            )
        }
    };

    let content_type = content_type_for(&path);
    write_http_response(
        stream,
        "200 OK",
        content_type,
        if method == "HEAD" {
            None
        } else {
            Some(contents.as_slice())
        },
    )
}

fn write_http_response(
    stream: &mut TcpStream,
    status: &str,
    content_type: &str,
    body: Option<&[u8]>,
) -> io::Result<()> {
    let length = body.map(|value| value.len()).unwrap_or(0);
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {length}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n"
    )?;
    if let Some(contents) = body {
        stream.write_all(contents)?;
    }
    stream.flush()
}

fn resolve_static_path(roots: &StaticRoots, request_target: &str) -> Option<PathBuf> {
    let path_part = request_target.split('?').next().unwrap_or("/");
    let decoded = percent_decode(path_part)?;
    let normalized = if decoded == "/" {
        "/web/".to_string()
    } else {
        decoded
    };

    let mut segments = normalized
        .trim_start_matches('/')
        .split('/')
        .filter(|segment| !segment.is_empty());
    let namespace = segments.next()?;
    let mut resolved = match namespace {
        "web" => roots.web_root.clone(),
        "session" => roots.session_root.clone(),
        _ => return None,
    };
    for segment in segments {
        if segment.is_empty() {
            continue;
        }
        if segment == "." || segment == ".." {
            return None;
        }
        resolved.push(segment);
    }

    if normalized.ends_with('/') {
        resolved.push("index.html");
    }
    Some(resolved)
}

fn percent_decode(input: &str) -> Option<String> {
    let bytes = input.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'%' if index + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[index + 1..index + 3]).ok()?;
                let value = u8::from_str_radix(hex, 16).ok()?;
                decoded.push(value);
                index += 3;
            }
            b'+' => {
                decoded.push(b' ');
                index += 1;
            }
            value => {
                decoded.push(value);
                index += 1;
            }
        }
    }
    String::from_utf8(decoded).ok()
}

fn content_type_for(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or("")
    {
        "html" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" => "application/javascript; charset=utf-8",
        "json" => "application/json; charset=utf-8",
        "md" => "text/markdown; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        _ => "application/octet-stream",
    }
}

fn open_browser_url(url: &str) {
    if env::var("TERMATH_OPEN_BROWSER").ok().as_deref() == Some("0") {
        return;
    }
    let _ = Command::new("open")
        .arg(url)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .or_else(|_| {
            Command::new("xdg-open")
                .arg(url)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
        })
        .or_else(|_| {
            Command::new("python3")
                .args(["-m", "webbrowser", url])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
        });
}

fn ensure_preview_server(context: &Context, port: u16) -> io::Result<()> {
    ensure_session_dir(context, None)?;
    if preview_server_responds(port) {
        return Ok(());
    }
    if !port_is_free(port) {
        return Err(io::Error::new(
            io::ErrorKind::AddrInUse,
            format!("Port {port} is already in use by another process. Use --port to choose a different preview port."),
        ));
    }

    let server_log = context.session_root.join("preview-server.log");
    let server_pid = context.session_root.join("preview-server.pid");
    let log = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&server_log)?;
    let current_exe = env::current_exe()?;
    let child = Command::new(current_exe)
        .args([
            "__serve-static",
            &port.to_string(),
            context.root.to_str().unwrap_or("."),
            context.session_root.to_str().unwrap_or("./session"),
        ])
        .stdout(Stdio::from(log.try_clone()?))
        .stderr(Stdio::from(log))
        .spawn()?;
    fs::write(server_pid, format!("{}\n", child.id()))?;

    for _ in 0..50 {
        if preview_server_responds(port) {
            return Ok(());
        }
        thread::sleep(Duration::from_millis(100));
    }

    Err(io::Error::new(
        io::ErrorKind::TimedOut,
        format!("Preview server failed to start on port {port}"),
    ))
}

fn process_is_running(pid: &str) -> bool {
    Command::new("kill")
        .arg("-0")
        .arg(pid.trim())
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}

fn ensure_window_binary(context: &Context) -> io::Result<()> {
    let source = context.root.join("native").join("WindowHost.swift");
    fs::create_dir_all(&context.build_dir)?;
    fs::create_dir_all(&context.module_cache)?;
    let needs_build = if !context.window_bin.is_file() {
        true
    } else {
        let source_mtime = source.metadata()?.modified()?;
        let binary_mtime = context.window_bin.metadata()?.modified()?;
        source_mtime > binary_mtime
    };
    if needs_build {
        let status = Command::new("swiftc")
            .args([
                "-module-cache-path",
                context.module_cache.to_str().unwrap_or(""),
                "-O",
                "-framework",
                "Cocoa",
                "-framework",
                "WebKit",
                source.to_str().unwrap_or(""),
                "-o",
                context.window_bin.to_str().unwrap_or(""),
            ])
            .status()?;
        if !status.success() {
            return Err(io::Error::new(io::ErrorKind::Other, "swiftc failed"));
        }
    }
    Ok(())
}

fn start_native_window(
    context: &Context,
    kind: &str,
    url: &str,
    pid_file: &Path,
    width: &str,
    height: &str,
    title: &str,
    floating: bool,
) -> io::Result<()> {
    ensure_session_dir(context, None)?;
    ensure_window_binary(context)?;

    if pid_file.is_file() {
        let pid = fs::read_to_string(pid_file).unwrap_or_default();
        if !pid.trim().is_empty() && process_is_running(&pid) {
            println!("{kind} window already running at {url}");
            return Ok(());
        }
        let _ = fs::remove_file(pid_file);
    }

    let child = Command::new(&context.window_bin)
        .args([
            "--url",
            url,
            "--width",
            width,
            "--height",
            height,
            "--title",
            title,
            "--floating",
            if floating { "true" } else { "false" },
            "--pid-file",
            pid_file.to_str().unwrap_or(""),
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    fs::write(pid_file, format!("{}\n", child.id()))?;
    println!("Started {kind} window at {url}");
    Ok(())
}

fn session_title_for(base: &str, session_id: &str) -> String {
    if session_id.is_empty() {
        base.to_string()
    } else {
        format!("{base} [{session_id}]")
    }
}

fn refresh_session_index(context: &Context) -> io::Result<()> {
    if context.explicit_session_dir.is_some() {
        return Ok(());
    }
    ensure_session_dir(context, None)?;
    let _ = session::write_index(&context.session_root)?;
    Ok(())
}

fn resolve_managed_session_id(context: &Context, selector: &str) -> io::Result<String> {
    let payload = session::write_index(&context.session_root)?;
    let value = match selector {
        "" | "latest" | "auto" => payload.active_session.or(payload.latest_session),
        "active" => payload.active_session,
        other => payload
            .sessions
            .iter()
            .find(|entry| entry.id == other)
            .map(|entry| entry.id.clone()),
    };
    value.ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "No sessions."))
}

fn resolve_session_selector(context: &Context, selector: &str) -> io::Result<String> {
    if selector.is_empty() {
        return Ok(String::new());
    }
    match selector {
        "latest" | "active" => {
            if context.explicit_session_dir.is_some() {
                Ok(String::new())
            } else {
                resolve_managed_session_id(context, selector)
            }
        }
        value => {
            validate_session_id(value)?;
            Ok(value.to_string())
        }
    }
}

fn profiles_command(context: &Context, args: &[String]) -> io::Result<i32> {
    match args.first().map(String::as_str).unwrap_or("") {
        "list" => {
            let mut names = Vec::new();
            for entry in fs::read_dir(&context.profiles_dir)? {
                let path = entry?.path();
                if path.extension().and_then(|value| value.to_str()) == Some("json") {
                    if let Some(name) = path.file_stem().and_then(|value| value.to_str()) {
                        names.push(name.to_string());
                    }
                }
            }
            names.sort();
            for name in names {
                println!("{name}");
            }
            Ok(0)
        }
        "show" if args.len() == 2 => {
            let path = profile_path_for(context, &args[1])?;
            print!("{}", fs::read_to_string(path)?);
            Ok(0)
        }
        _ => {
            usage();
            Ok(2)
        }
    }
}

fn sessions_command(context: &Context, args: &[String]) -> io::Result<i32> {
    let root = session_manager_root(context);
    match args.first().map(String::as_str).unwrap_or("list") {
        "list" => session::list(&root),
        "clean" => session::clean(&root),
        _ => {
            usage();
            Ok(2)
        }
    }
}

fn preview_command(context: &Context, args: &[String]) -> io::Result<i32> {
    let mut port = context.default_port;
    let mut open_mode =
        env::var("TERMATH_PREVIEW_OPEN_MODE").unwrap_or_else(|_| "window".to_string());
    let mut theme = env::var("TERMATH_THEME").unwrap_or_default();
    let mut session_selector = env::var("TERMATH_SESSION_ID").unwrap_or_default();
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--session" => {
                session_selector = args.get(index + 1).cloned().unwrap_or_default();
                index += 2;
            }
            "--port" => {
                port = args
                    .get(index + 1)
                    .and_then(|value| value.parse::<u16>().ok())
                    .unwrap_or(context.default_port);
                index += 2;
            }
            "--open" => {
                open_mode = args.get(index + 1).cloned().unwrap_or_default();
                index += 2;
            }
            "--theme" => {
                theme = args.get(index + 1).cloned().unwrap_or_default();
                index += 2;
            }
            "--no-open" => {
                open_mode = "none".to_string();
                index += 1;
            }
            _ => {
                usage();
                return Ok(2);
            }
        }
    }

    if !matches!(open_mode.as_str(), "window" | "browser" | "none") {
        eprintln!("Unknown preview open mode: {open_mode}");
        return Ok(2);
    }

    let session_id = resolve_session_selector(context, &session_selector)?;
    let url = preview_url_for(port, &theme, &session_id);
    if port_is_listening(port) {
        if preview_server_responds(port) {
            println!("Preview already available at {url}");
        } else {
            eprintln!("Port {port} is already in use by another process. Use --port to choose a different preview port.");
            return Ok(1);
        }
    } else {
        println!("Serving {} at {url}", context.root.display());
    }

    match open_mode.as_str() {
        "window" => {
            ensure_preview_server(context, port)?;
            let pid_file = window_pid_file_for(context, "preview-window", Some(&session_id))?;
            start_native_window(
                context,
                "preview",
                &url,
                &pid_file,
                &env::var("TERMATH_PREVIEW_WIDTH").unwrap_or_else(|_| "1180".to_string()),
                &env::var("TERMATH_PREVIEW_HEIGHT").unwrap_or_else(|_| "860".to_string()),
                &session_title_for("termath Preview", &session_id),
                false,
            )?;
        }
        "browser" => {
            ensure_preview_server(context, port)?;
            open_browser_url(&url);
        }
        "none" => {
            if !port_is_listening(port) {
                ensure_preview_server(context, port)?;
            }
        }
        _ => {}
    }

    Ok(0)
}

fn sidecar_command(context: &Context, args: &[String]) -> io::Result<i32> {
    let mut port = context.default_port;
    let mut open_mode =
        env::var("TERMATH_SIDECAR_OPEN_MODE").unwrap_or_else(|_| "window".to_string());
    let mut theme = env::var("TERMATH_THEME").unwrap_or_default();
    let mut session_selector = env::var("TERMATH_SESSION_ID").unwrap_or_default();
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--session" => {
                session_selector = args.get(index + 1).cloned().unwrap_or_default();
                index += 2;
            }
            "--port" => {
                port = args
                    .get(index + 1)
                    .and_then(|value| value.parse::<u16>().ok())
                    .unwrap_or(context.default_port);
                index += 2;
            }
            "--open" => {
                open_mode = args.get(index + 1).cloned().unwrap_or_default();
                index += 2;
            }
            "--theme" => {
                theme = args.get(index + 1).cloned().unwrap_or_default();
                index += 2;
            }
            "--no-open" => {
                open_mode = "none".to_string();
                index += 1;
            }
            _ => {
                usage();
                return Ok(2);
            }
        }
    }

    if !matches!(open_mode.as_str(), "window" | "browser" | "none") {
        eprintln!("Unknown sidecar open mode: {open_mode}");
        return Ok(2);
    }

    let session_id = resolve_session_selector(context, &session_selector)?;
    ensure_preview_server(context, port)?;
    let url = sidecar_url_for(port, &theme, &session_id);
    match open_mode.as_str() {
        "window" => {
            let pid_file = window_pid_file_for(context, "sidecar", Some(&session_id))?;
            start_native_window(
                context,
                "sidecar",
                &url,
                &pid_file,
                &env::var("TERMATH_SIDECAR_WIDTH").unwrap_or_else(|_| "420".to_string()),
                &env::var("TERMATH_SIDECAR_HEIGHT").unwrap_or_else(|_| "860".to_string()),
                &session_title_for("termath Sidecar", &session_id),
                true,
            )?;
        }
        "browser" => open_browser_url(&url),
        "none" => {}
        _ => {}
    }
    Ok(0)
}

fn attach_command(context: &Context, args: &[String]) -> io::Result<i32> {
    let mut surface = "sidecar".to_string();
    let mut profile_name = String::new();
    let mut session_id = env::var("TERMATH_SESSION_ID").unwrap_or_default();
    let mut port = context.default_port;
    let mut theme = env::var("TERMATH_THEME").unwrap_or_default();
    let mut open_mode =
        env::var("TERMATH_PREVIEW_OPEN_MODE").unwrap_or_else(|_| "window".to_string());
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--surface" => {
                surface = args.get(index + 1).cloned().unwrap_or_default();
                index += 2;
            }
            "--profile" => {
                profile_name = args.get(index + 1).cloned().unwrap_or_default();
                index += 2;
            }
            "--session" => {
                session_id = args.get(index + 1).cloned().unwrap_or_default();
                index += 2;
            }
            "--port" => {
                port = args
                    .get(index + 1)
                    .and_then(|value| value.parse::<u16>().ok())
                    .unwrap_or(context.default_port);
                index += 2;
            }
            "--theme" => {
                theme = args.get(index + 1).cloned().unwrap_or_default();
                index += 2;
            }
            "--open" => {
                open_mode = args.get(index + 1).cloned().unwrap_or_default();
                index += 2;
            }
            "--no-open" => {
                open_mode = "none".to_string();
                index += 1;
            }
            "--" => {
                index += 1;
                break;
            }
            _ => {
                usage();
                return Ok(2);
            }
        }
    }
    let command = args[index..].to_vec();
    if command.is_empty() {
        usage();
        return Ok(2);
    }
    if profile_name.is_empty() {
        profile_name = profile_name_for_command(context, &command[0]);
    }
    if session_id.is_empty() {
        session_id = create_session_id(&command[0]);
    }
    validate_session_id(&session_id)?;

    match surface.as_str() {
        "sidecar" => {
            if !matches!(open_mode.as_str(), "window" | "browser" | "none") {
                eprintln!("Unknown sidecar open mode: {open_mode}");
                return Ok(2);
            }
            ensure_preview_server(context, port)?;
            let url = sidecar_url_for(port, &theme, &session_id);
            match open_mode.as_str() {
                "window" => {
                    let pid_file = window_pid_file_for(context, "sidecar", Some(&session_id))?;
                    start_native_window(
                        context,
                        "sidecar",
                        &url,
                        &pid_file,
                        &env::var("TERMATH_SIDECAR_WIDTH").unwrap_or_else(|_| "420".to_string()),
                        &env::var("TERMATH_SIDECAR_HEIGHT").unwrap_or_else(|_| "860".to_string()),
                        &session_title_for("termath Sidecar", &session_id),
                        true,
                    )?;
                }
                "browser" => open_browser_url(&url),
                "none" => {}
                _ => {}
            }
        }
        "preview" => {
            if !matches!(open_mode.as_str(), "window" | "browser" | "none") {
                eprintln!("Unknown preview open mode: {open_mode}");
                return Ok(2);
            }
            ensure_preview_server(context, port)?;
            let url = preview_url_for(port, &theme, &session_id);
            match open_mode.as_str() {
                "window" => {
                    let pid_file =
                        window_pid_file_for(context, "preview-window", Some(&session_id))?;
                    start_native_window(
                        context,
                        "preview",
                        &url,
                        &pid_file,
                        &env::var("TERMATH_PREVIEW_WIDTH").unwrap_or_else(|_| "1180".to_string()),
                        &env::var("TERMATH_PREVIEW_HEIGHT").unwrap_or_else(|_| "860".to_string()),
                        &session_title_for("termath Preview", &session_id),
                        false,
                    )?;
                }
                "browser" => open_browser_url(&url),
                "none" => {}
                _ => {}
            }
        }
        _ => {
            eprintln!("Unknown attach surface: {surface}");
            return Ok(2);
        }
    }

    run_command_inner(context, &profile_name, &session_id, &command, port)
}

fn run_command(context: &Context, args: &[String], display_port: Option<u16>) -> io::Result<i32> {
    let mut profile_name = String::new();
    let mut session_id = env::var("TERMATH_SESSION_ID").unwrap_or_default();
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--profile" => {
                profile_name = args.get(index + 1).cloned().unwrap_or_default();
                index += 2;
            }
            "--session" => {
                session_id = args.get(index + 1).cloned().unwrap_or_default();
                index += 2;
            }
            "--" => {
                index += 1;
                break;
            }
            value if value.starts_with('-') => {
                usage();
                return Ok(2);
            }
            _ => break,
        }
    }

    let command = args[index..].to_vec();
    if command.is_empty() {
        usage();
        return Ok(2);
    }
    if profile_name.is_empty() {
        profile_name = profile_name_for_command(context, &command[0]);
    }
    if matches!(session_id.as_str(), "latest" | "active") {
        eprintln!("run requires a concrete session id, not {session_id}");
        return Ok(2);
    }
    if session_id.is_empty() {
        session_id = if context.explicit_session_dir.is_some() {
            "default".to_string()
        } else {
            create_session_id(&command[0])
        };
    }
    validate_session_id(&session_id)?;
    run_command_inner(
        context,
        &profile_name,
        &session_id,
        &command,
        display_port.unwrap_or(context.default_port),
    )
}

fn run_command_inner(
    context: &Context,
    profile_name: &str,
    session_id: &str,
    command: &[String],
    display_port: u16,
) -> io::Result<i32> {
    let profile_path = profile_path_for(context, profile_name)?;
    let _ = load_profile(&profile_path)?;
    let session_dir = session_data_dir_for(context, session_id);
    ensure_session_dir(context, Some(&session_dir))?;

    let fifo_path = session_dir.join("live.pipe");
    let raw_log = session_dir.join("raw.typescript");
    let preview_md = session_dir.join("preview.md");
    let status_json = session_dir.join("status.json");
    let math_json = session_dir.join("math.json");

    let _ = fs::remove_file(&fifo_path);
    let status = Command::new("mkfifo").arg(&fifo_path).status()?;
    if !status.success() {
        return Err(io::Error::new(io::ErrorKind::Other, "mkfifo failed"));
    }
    fs::write(&raw_log, "")?;

    let current_exe = env::current_exe()?;
    let mut parser_child = Command::new(current_exe)
        .arg("__stream-to-markdown")
        .arg(&fifo_path)
        .arg(&preview_md)
        .arg(&status_json)
        .arg(&raw_log)
        .arg(&math_json)
        .arg(&profile_path)
        .arg(session_id)
        .args(command)
        .spawn()?;
    refresh_session_index(context)?;

    println!("Session: {session_id}");
    println!("Profile: {profile_name}");
    println!("Live transcript: {}", preview_md.display());
    println!("Math feed: {}", math_json.display());
    println!(
        "Browser preview: {}",
        preview_url_for(display_port, "", session_id)
    );
    println!(
        "Sidecar preview: {}",
        sidecar_url_for(display_port, "", session_id)
    );
    println!();

    let script_status = run_script_capture(&fifo_path, command)?;
    let _ = parser_child.wait();
    let _ = fs::remove_file(&fifo_path);
    refresh_session_index(context)?;
    Ok(exit_code(script_status))
}

fn run_script_capture(fifo_path: &Path, command: &[String]) -> io::Result<ExitStatus> {
    if cfg!(target_os = "macos") {
        Command::new("script")
            .arg("-qF")
            .arg(fifo_path)
            .args(command)
            .status()
    } else {
        let command_string = command
            .iter()
            .map(|value| shell_quote(value))
            .collect::<Vec<_>>()
            .join(" ");
        Command::new("script")
            .args(["-qef", "--command", &command_string])
            .arg(fifo_path)
            .status()
    }
}

fn shell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\"'\"'"))
}

fn exit_code(status: ExitStatus) -> i32 {
    status.code().unwrap_or(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_roots() -> StaticRoots {
        StaticRoots {
            web_root: PathBuf::from("/tmp/termath-root/web"),
            session_root: PathBuf::from("/tmp/termath-session"),
        }
    }

    #[test]
    fn resolve_static_path_maps_root_to_web_index() {
        let roots = sample_roots();
        let expected = roots.web_root.join("index.html");
        assert_eq!(
            resolve_static_path(&roots, "/").as_deref(),
            Some(expected.as_path())
        );
    }

    #[test]
    fn resolve_static_path_allows_web_and_session_namespaces_only() {
        let roots = sample_roots();
        let web_asset = roots.web_root.join("app.js");
        let session_asset = roots.session_root.join("index.json");
        assert_eq!(
            resolve_static_path(&roots, "/web/app.js").as_deref(),
            Some(web_asset.as_path())
        );
        assert_eq!(
            resolve_static_path(&roots, "/session/index.json").as_deref(),
            Some(session_asset.as_path())
        );
        assert!(resolve_static_path(&roots, "/.git/config").is_none());
    }

    #[test]
    fn resolve_static_path_rejects_parent_segments() {
        let roots = sample_roots();
        assert!(resolve_static_path(&roots, "/../../etc/passwd").is_none());
        assert!(resolve_static_path(&roots, "/session/%2e%2e/secrets.txt").is_none());
    }

    #[test]
    fn percent_decode_handles_spaces() {
        assert_eq!(
            percent_decode("/session/a%20b").as_deref(),
            Some("/session/a b")
        );
    }
}
