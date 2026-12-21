//! `.desktop` application discovery, frecency persistence, scoring, and launching.

use std::collections::{HashMap, HashSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const FIELD_CODES: &[&str] = &[
    "%f", "%F", "%u", "%U", "%d", "%D", "%n", "%N", "%i", "%c", "%k", "%v", "%m",
];

#[derive(Clone, Debug)]
pub struct AppEntry {
    pub id: String,
    pub name: String,
    pub sub: String,
    pub name_l: String,
    pub search_blob: String,
    pub icon_name: String,
    pub exec_raw: String,
    pub terminal: bool,
    pub path_dir: Option<String>,
}

fn frecency_path() -> PathBuf {
    let base = env::var("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            PathBuf::from(env::var("HOME").unwrap_or_else(|_| "/tmp".into()))
                .join(".local/share")
        });
    base.join("app-launcher/frecency.json")
}

pub fn load_frecency() -> HashMap<String, i64> {
    let p = frecency_path();
    let Ok(txt) = fs::read_to_string(p) else {
        return HashMap::new();
    };
    serde_json::from_str::<HashMap<String, i64>>(&txt).unwrap_or_default()
}

pub fn save_frecency(counts: &HashMap<String, i64>) {
    let p = frecency_path();
    if let Some(parent) = p.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(txt) = serde_json::to_string(counts) {
        let _ = fs::write(p, txt);
    }
}

fn desktop_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let home = PathBuf::from(env::var("HOME").unwrap_or_else(|_| "/tmp".into()));
    let data_home = env::var("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| home.join(".local/share"));
    dirs.push(data_home.join("applications"));

    let xdg_dirs = env::var("XDG_DATA_DIRS")
        .unwrap_or_else(|_| "/usr/local/share:/usr/share".into());
    for part in xdg_dirs.split(':') {
        if !part.is_empty() {
            dirs.push(PathBuf::from(part).join("applications"));
        }
    }
    dirs
}

fn parse_desktop_file(path: &Path, id: String) -> Option<AppEntry> {
    let content = fs::read_to_string(path).ok()?;
    let mut in_entry = false;
    let mut entry_type = String::new();
    let mut name = String::new();
    let mut generic_name = String::new();
    let mut comment = String::new();
    let mut keywords = String::new();
    let mut exec_raw = String::new();
    let mut icon_name = String::new();
    let mut path_dir: Option<String> = None;
    let mut terminal = false;
    let mut no_display = false;
    let mut hidden = false;
    let mut only_show_in = String::new();
    let mut not_show_in = String::new();

    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            in_entry = line == "[Desktop Entry]";
            continue;
        }
        if !in_entry {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let k = k.trim();
        let v = v.trim();
        match k {
            "Type" => entry_type = v.to_string(),
            "Name" => name = v.to_string(),
            "GenericName" => generic_name = v.to_string(),
            "Comment" => comment = v.to_string(),
            "Keywords" => keywords = v.to_string(),
            "Exec" => exec_raw = v.to_string(),
            "Icon" => icon_name = v.to_string(),
            "Path" if !v.is_empty() => path_dir = Some(v.to_string()),
            "Terminal" => terminal = v.eq_ignore_ascii_case("true"),
            "NoDisplay" => no_display = v.eq_ignore_ascii_case("true"),
            "Hidden" => hidden = v.eq_ignore_ascii_case("true"),
            "OnlyShowIn" => only_show_in = v.to_string(),
            "NotShowIn" => not_show_in = v.to_string(),
            _ => {}
        }
    }

    if entry_type != "Application" || no_display || hidden || name.is_empty() || exec_raw.is_empty()
    {
        return None;
    }

    let cur_desktop = env::var("XDG_CURRENT_DESKTOP")
        .unwrap_or_else(|_| "niri".into())
        .to_lowercase();
    if !only_show_in.is_empty() {
        let allowed = only_show_in
            .split(';')
            .any(|d| !d.is_empty() && d.to_lowercase() == cur_desktop);
        if !allowed {
            return None;
        }
    }
    if !not_show_in.is_empty() {
        let denied = not_show_in
            .split(';')
            .any(|d| !d.is_empty() && d.to_lowercase() == cur_desktop);
        if denied {
            return None;
        }
    }

    let sub = if !comment.is_empty() {
        comment.clone()
    } else {
        generic_name.clone()
    };
    let name_l = name.to_lowercase();
    let search_blob = format!(
        "{} {} {} {} {}",
        name, generic_name, comment, keywords, id
    )
    .to_lowercase();

    Some(AppEntry {
        id,
        name,
        sub,
        name_l,
        search_blob,
        icon_name,
        exec_raw,
        terminal,
        path_dir,
    })
}

pub fn load_apps() -> Vec<AppEntry> {
    let mut apps = Vec::new();
    let mut seen_ids = HashSet::new();
    let mut seen_names = HashSet::new();

    for dir in desktop_dirs() {
        let Ok(rd) = fs::read_dir(&dir) else {
            continue;
        };
        let mut paths: Vec<PathBuf> = rd
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("desktop"))
            .collect();
        paths.sort();

        for path in paths {
            let Some(id) = path.file_name().and_then(|n| n.to_str()).map(String::from) else {
                continue;
            };
            if !seen_ids.insert(id.clone()) {
                continue;
            }
            if let Some(app) = parse_desktop_file(&path, id) {
                let key = (app.name_l.clone(), app.exec_raw.clone());
                if seen_names.insert(key) {
                    apps.push(app);
                }
            }
        }
    }
    apps
}

pub fn score_app(
    app: &AppEntry,
    tokens: &[&str],
    frecency: &HashMap<String, i64>,
) -> Option<(i32, i64, String)> {
    let freq = *frecency.get(&app.id).unwrap_or(&0);
    if tokens.is_empty() {
        return Some((0, -freq, app.name_l.clone()));
    }
    for tok in tokens {
        if !app.search_blob.contains(tok) {
            return None;
        }
    }
    let q = tokens.join(" ");
    let tier = if app.name_l.starts_with(&q) {
        0
    } else if app.name_l.contains(&q) {
        1
    } else if tokens.iter().all(|t| app.name_l.contains(t)) {
        2
    } else {
        3
    };
    Some((tier, -freq, app.name_l.clone()))
}

fn split_exec(cmdline: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut cur = String::new();
    let mut in_single = false;
    let mut in_double = false;
    let mut esc = false;

    for ch in cmdline.chars() {
        if esc {
            cur.push(ch);
            esc = false;
            continue;
        }
        match ch {
            '\\' if !in_single => esc = true,
            '\'' if !in_double => in_single = !in_single,
            '"' if !in_single => in_double = !in_double,
            c if c.is_whitespace() && !in_single && !in_double => {
                if !cur.is_empty() {
                    args.push(std::mem::take(&mut cur));
                }
            }
            c => cur.push(c),
        }
    }
    if !cur.is_empty() {
        args.push(cur);
    }

    let mut cleaned = Vec::new();
    for tok in args {
        if FIELD_CODES.contains(&tok.as_str()) {
            continue;
        }
        let mut s = tok;
        for fc in FIELD_CODES {
            s = s.replace(fc, "");
        }
        let s = s.replace("%%", "%");
        if !s.is_empty() {
            cleaned.push(s);
        }
    }
    cleaned
}

pub fn launch_app(app: &AppEntry, frecency: &mut HashMap<String, i64>) {
    let mut argv = split_exec(&app.exec_raw);
    if argv.is_empty() {
        return;
    }
    *frecency.entry(app.id.clone()).or_insert(0) += 1;
    save_frecency(frecency);

    let (prog, rest): (String, Vec<String>) = if app.terminal {
        let mut r = vec!["-e".to_string()];
        r.extend(argv);
        ("ghostty".to_string(), r)
    } else {
        let p = argv.remove(0);
        (p, argv)
    };

    let mut cmd = Command::new(&prog);
    cmd.args(&rest)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if let Some(dir) = &app.path_dir {
        if Path::new(dir).is_dir() {
            cmd.current_dir(dir);
        }
    }
    let _ = cmd.spawn();
}
