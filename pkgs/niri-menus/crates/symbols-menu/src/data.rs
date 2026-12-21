//! Symbol CSV loader (rofimoji data), curated LaTeX commands, frecency/recent state,
//! and clipboard snapshot/restore helpers.

use std::collections::{HashMap, HashSet};
use std::env;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub const DATA_DIR: &str = env!("DATA_DIR");
pub const WL_COPY: &str = env!("WL_COPY_BIN");
pub const WL_PASTE: &str = env!("WL_PASTE_BIN");
pub const WTYPE: &str = env!("WTYPE_BIN");
pub const NOTIFY: &str = env!("NOTIFY_BIN");

pub const MAX_RECENT_SAVED: usize = 40;
pub const MAX_RENDER: usize = 120;

pub const TABS: &[(&str, &str)] = &[
    ("All", "*all*"),
    ("Emoji", "emojis_"),
    ("Kaomoji", "kaomoji.csv"),
    ("Nerd Font", "nerd_font.csv"),
    ("Math", "math.csv"),
    ("LaTeX", "*latex*"),
];

#[derive(Clone, Debug)]
pub struct SymbolEntry {
    pub glyph: String,
    pub desc: String,
    pub blob: String,
    pub is_kaomoji: bool,
    pub is_latex: bool,
}

const LATEX_RAW: &[(&str, &str)] = &[
    (r"\alpha", "α greek lowercase alpha"),
    (r"\beta", "β greek lowercase beta"),
    (r"\gamma", "γ greek lowercase gamma"),
    (r"\delta", "δ greek lowercase delta"),
    (r"\epsilon", "ϵ greek lowercase epsilon"),
    (r"\varepsilon", "ε greek lowercase varepsilon"),
    (r"\zeta", "ζ greek lowercase zeta"),
    (r"\eta", "η greek lowercase eta"),
    (r"\theta", "θ greek lowercase theta"),
    (r"\vartheta", "ϑ greek lowercase vartheta"),
    (r"\iota", "ι greek lowercase iota"),
    (r"\kappa", "κ greek lowercase kappa"),
    (r"\lambda", "λ greek lowercase lambda"),
    (r"\mu", "μ greek lowercase mu"),
    (r"\nu", "ν greek lowercase nu"),
    (r"\xi", "ξ greek lowercase xi"),
    (r"\pi", "π greek lowercase pi"),
    (r"\rho", "ρ greek lowercase rho"),
    (r"\sigma", "σ greek lowercase sigma"),
    (r"\tau", "τ greek lowercase tau"),
    (r"\upsilon", "υ greek lowercase upsilon"),
    (r"\phi", "ϕ greek lowercase phi"),
    (r"\varphi", "φ greek lowercase varphi"),
    (r"\chi", "χ greek lowercase chi"),
    (r"\psi", "ψ greek lowercase psi"),
    (r"\omega", "ω greek lowercase omega"),
    (r"\Gamma", "Γ greek uppercase Gamma"),
    (r"\Delta", "Δ greek uppercase Delta"),
    (r"\Theta", "Θ greek uppercase Theta"),
    (r"\Lambda", "Λ greek uppercase Lambda"),
    (r"\Xi", "Ξ greek uppercase Xi"),
    (r"\Pi", "Π greek uppercase Pi"),
    (r"\Sigma", "Σ greek uppercase Sigma"),
    (r"\Upsilon", "Υ greek uppercase Upsilon"),
    (r"\Phi", "Φ greek uppercase Phi"),
    (r"\Psi", "Ψ greek uppercase Psi"),
    (r"\Omega", "Ω greek uppercase Omega"),
    (r"\neq", "≠ not equal"),
    (r"\leq", "≤ less than or equal"),
    (r"\geq", "≥ greater than or equal"),
    (r"\ll", "≪ much less than"),
    (r"\gg", "≫ much greater than"),
    (r"\approx", "≈ approximately equal"),
    (r"\equiv", "≡ equivalent / congruent"),
    (r"\sim", "∼ similar / distributed as"),
    (r"\simeq", "≃ asymptotically equal"),
    (r"\cong", "≅ congruent / isomorphic"),
    (r"\propto", "∝ proportional to"),
    (r"\perp", "⊥ perpendicular / orthogonal"),
    (r"\parallel", "∥ parallel"),
    (r"\mid", "∣ divides / such that"),
    (r"\in", "∈ element of"),
    (r"\notin", "∉ not element of"),
    (r"\subset", "⊂ proper subset"),
    (r"\subseteq", "⊆ subset or equal"),
    (r"\supset", "⊃ proper superset"),
    (r"\supseteq", "⊇ superset or equal"),
    (r"\cup", "∪ union"),
    (r"\cap", "∩ intersection"),
    (r"\setminus", "∖ set difference"),
    (r"\emptyset", "∅ empty set"),
    (r"\varnothing", "∅ empty set variant"),
    (r"\forall", "∀ for all"),
    (r"\exists", "∃ there exists"),
    (r"\nexists", "∄ does not exist"),
    (r"\neg", "¬ logical not"),
    (r"\land", "∧ logical and"),
    (r"\lor", "∨ logical or"),
    (r"\oplus", "⊕ xor / direct sum"),
    (r"\otimes", "⊗ tensor product"),
    (r"\to", "→ right arrow / maps to"),
    (r"\leftarrow", "← left arrow"),
    (r"\leftrightarrow", "↔ double arrow"),
    (r"\implies", "⟹ implies"),
    (r"\impliedby", "⟸ implied by"),
    (r"\iff", "⟺ if and only if"),
    (r"\mapsto", "↦ maps to"),
    (r"\uparrow", "↑ up arrow"),
    (r"\downarrow", "↓ down arrow"),
    (r"\pm", "± plus-minus"),
    (r"\mp", "∓ minus-plus"),
    (r"\times", "× times / cross product"),
    (r"\cdot", "⋅ dot / scalar product"),
    (r"\div", "÷ division"),
    (r"\infty", "∞ infinity"),
    (r"\partial", "∂ partial derivative"),
    (r"\nabla", "∇ nabla / gradient"),
    (r"\sum", "∑ summation"),
    (r"\prod", "∏ product"),
    (r"\int", "∫ integral"),
    (r"\iint", "∬ double integral"),
    (r"\iiint", "∭ triple integral"),
    (r"\oint", "∮ contour integral"),
    (r"\lim", "lim limit"),
    (r"\sup", "sup supremum"),
    (r"\inf", "inf infimum"),
    (r"\arg\min", "argmin argument minimum"),
    (r"\arg\max", "argmax argument maximum"),
    (r"\ldots", "… horizontal ellipsis"),
    (r"\cdots", "⋯ centered ellipsis"),
    (r"\vdots", "⋮ vertical ellipsis"),
    (r"\ddots", "⋱ diagonal ellipsis"),
    (r"\angle", "∠ angle"),
    (r"\degree", "° degree"),
    (r"\prime", "′ prime"),
    (r"\checkmark", "✓ checkmark"),
    (r"\therefore", "∴ therefore"),
    (r"\because", "∵ because"),
    (r"\square", "□ QED square"),
    (r"\blacksquare", "■ QED filled square"),
    (r"\frac{a}{b}", "fraction a over b"),
    (r"\sqrt{x}", "√ square root"),
    (r"\vec{x}", "vector arrow accent"),
    (r"\hat{x}", "hat / estimator accent"),
    (r"\bar{x}", "bar / mean accent"),
    (r"\tilde{x}", "tilde accent"),
    (r"\dot{x}", "time derivative dot"),
    (r"\mathbb{N}", "ℕ natural numbers"),
    (r"\mathbb{Z}", "ℤ integers"),
    (r"\mathbb{Q}", "ℚ rationals"),
    (r"\mathbb{R}", "ℝ real numbers"),
    (r"\mathbb{C}", "ℂ complex numbers"),
    (r"\mathbb{E}", "𝔼 expectation"),
    (r"\mathbb{P}", "ℙ probability"),
    (r"\mathcal{O}", "𝒪 big-O complexity"),
    (r"\left(  \right)", "auto-sized parentheses"),
    (r"\left[  \right]", "auto-sized brackets"),
    (r"\left\{  \right\}", "auto-sized braces"),
    (r"\left\|  \right\|", "auto-sized norm bars"),
    (r"\begin{cases}  \end{cases}", "piecewise cases block"),
    (r"\begin{pmatrix}  \end{pmatrix}", "parenthesized matrix"),
    (r"\begin{bmatrix}  \end{bmatrix}", "bracketed matrix"),
];

fn state_path() -> PathBuf {
    let base = env::var("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            PathBuf::from(env::var("HOME").unwrap_or_else(|_| "/tmp".into()))
                .join(".local/share")
        });
    base.join("symbols-menu/frecency.json")
}

#[derive(serde::Serialize, serde::Deserialize, Default)]
struct SavedState {
    #[serde(default)]
    frecency: HashMap<String, i64>,
    #[serde(default)]
    recent: Vec<String>,
}

pub fn load_state() -> (HashMap<String, i64>, Vec<String>) {
    let p = state_path();
    if let Ok(txt) = fs::read_to_string(&p) {
        if let Ok(st) = serde_json::from_str::<SavedState>(&txt) {
            let mut rec = st.recent;
            rec.truncate(MAX_RECENT_SAVED);
            return (st.frecency, rec);
        }
        if let Ok(freq) = serde_json::from_str::<HashMap<String, i64>>(&txt) {
            return (freq, Vec::new());
        }
    }
    (HashMap::new(), Vec::new())
}

pub fn save_state(frecency: &HashMap<String, i64>, recent: &[String]) {
    let p = state_path();
    if let Some(parent) = p.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let st = SavedState {
        frecency: frecency.clone(),
        recent: recent.iter().take(MAX_RECENT_SAVED).cloned().collect(),
    };
    if let Ok(txt) = serde_json::to_string(&st) {
        let _ = fs::write(p, txt);
    }
}

fn strip_small_tags(s: &str) -> String {
    s.replace("<small>", "").replace("</small>", "")
}

pub fn load_latex_entries() -> Vec<SymbolEntry> {
    LATEX_RAW
        .iter()
        .map(|(cmd, desc)| SymbolEntry {
            glyph: (*cmd).to_string(),
            desc: (*desc).to_string(),
            blob: format!("{cmd} {desc} latex").to_lowercase(),
            is_kaomoji: false,
            is_latex: true,
        })
        .collect()
}

pub fn load_csv_tab(pattern: &str, is_kaomoji: bool) -> Vec<SymbolEntry> {
    let dir = Path::new(DATA_DIR);
    let Ok(rd) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut paths: Vec<PathBuf> = rd
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            let Some(name) = p.file_name().and_then(|n| n.to_str()) else {
                return false;
            };
            if name.ends_with(".additional.csv") || !name.ends_with(".csv") {
                return false;
            }
            if pattern.ends_with('_') {
                name.starts_with(pattern)
            } else {
                name == pattern
            }
        })
        .collect();
    paths.sort();

    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for path in paths {
        let Ok(txt) = fs::read_to_string(&path) else {
            continue;
        };
        for line in txt.lines() {
            let Some((glyph, raw_desc)) = line.split_once(' ') else {
                continue;
            };
            if glyph.is_empty() || !seen.insert(glyph.to_string()) {
                continue;
            }
            let desc = strip_small_tags(raw_desc).trim().to_string();
            if desc.is_empty() {
                continue;
            }
            let blob = format!("{glyph} {desc}").to_lowercase();
            out.push(SymbolEntry {
                glyph: glyph.to_string(),
                desc,
                blob,
                is_kaomoji,
                is_latex: false,
            });
        }
    }
    out
}

pub fn load_all_tabs() -> (Vec<Vec<SymbolEntry>>, HashMap<String, SymbolEntry>) {
    let emoji = load_csv_tab("emojis_", false);
    let kaomoji = load_csv_tab("kaomoji.csv", true);
    let nerd = load_csv_tab("nerd_font.csv", false);
    let math = load_csv_tab("math.csv", false);
    let latex = load_latex_entries();

    let mut all = Vec::with_capacity(emoji.len() + kaomoji.len() + nerd.len() + math.len() + latex.len());
    let mut lookup = HashMap::new();
    for group in [&emoji, &kaomoji, &nerd, &math, &latex] {
        for e in group {
            if !lookup.contains_key(&e.glyph) {
                lookup.insert(e.glyph.clone(), e.clone());
                all.push(e.clone());
            }
        }
    }
    (vec![all, emoji, kaomoji, nerd, math, latex], lookup)
}

pub fn snapshot_clipboard() -> Option<(String, Vec<u8>)> {
    let types_out = Command::new(WL_PASTE)
        .arg("--list-types")
        .stderr(Stdio::null())
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())?;
    let types: Vec<&str> = types_out.lines().map(str::trim).filter(|s| !s.is_empty()).collect();
    let preferred = [
        "image/png",
        "image/jpeg",
        "image/webp",
        "image/gif",
        "text/plain;charset=utf-8",
        "text/plain",
    ];
    let chosen = preferred
        .iter()
        .find(|p| types.contains(p))
        .copied()
        .or_else(|| types.first().copied())?;
    let out = Command::new(WL_PASTE)
        .args(["--no-newline", "--type", chosen])
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if out.status.success() {
        Some((chosen.to_string(), out.stdout))
    } else {
        None
    }
}

pub fn copy_utf8(text: &str) {
    if let Ok(mut child) = Command::new(WL_COPY)
        .args(["--type", "text/plain;charset=utf-8"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(text.as_bytes());
        }
    }
}

pub fn restore_clipboard_if_unchanged(old: Option<(String, Vec<u8>)>, last_typed: Option<&[u8]>) {
    let (Some((mime, data)), Some(typed)) = (old, last_typed) else {
        return;
    };
    let cur = Command::new(WL_PASTE)
        .args(["--no-newline", "--type", "text/plain;charset=utf-8"])
        .stderr(Stdio::null())
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| o.stdout);
    if cur.as_deref() == Some(typed) {
        if let Ok(mut child) = Command::new(WL_COPY)
            .args(["--type", &mime])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(&data);
            }
        }
    }
}

pub fn send_shift_insert() {
    let _ = Command::new(WTYPE)
        .args(["-M", "shift", "-k", "Insert", "-m", "shift"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

pub fn notify_copied(glyph: &str) {
    let _ = Command::new(NOTIFY)
        .args(["-a", "Symbols", "-t", "1500", "Copied", glyph])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}
