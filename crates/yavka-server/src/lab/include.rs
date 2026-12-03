//! Splitting the config into several files: `include:` in config.yml (or in
//! an included file) names more files, by path or glob.
//!
//! ```yaml
//! include:
//!   - lab/infrastructure.yaml
//!   - lab/media/*.yaml
//! ```
//!
//! Paths are relative to the file that includes them and must stay inside
//! the config folder: no absolute paths, no `..`, no symlinks pointing out.
//! Loops are reported, and there are limits on depth and file count.

use std::collections::HashSet;
use std::path::{Component, Path, PathBuf};

use super::{FileDef, MAX_FILE_BYTES, Problem, at, parse_def};

pub const MAX_FILES: usize = 100;
pub const MAX_DEPTH: usize = 8;

/// One file of the config, read and parsed.
pub struct Part {
    /// Shown in problems: the path relative to the config folder.
    pub label: String,
    pub def: FileDef,
}

/// Everything read for one load: the parts in order, what to watch for
/// changes, and the problems found on the way.
#[derive(Default)]
pub struct Tree {
    pub parts: Vec<Part>,
    pub files: Vec<PathBuf>,
    /// Glob patterns (absolute) whose matches are watched, so a new file
    /// dropped into `lab/` is picked up.
    pub patterns: Vec<String>,
    pub errors: Vec<Problem>,
    pub warnings: Vec<Problem>,
    /// A file to read from this text instead of from disk: the editor
    /// checking a change before it is saved.
    over: Option<(PathBuf, String)>,
}

/// Reads the main file and its includes; `over` = (file, text) is read from
/// the text instead of from disk.
pub fn read_tree_with(root: &Path, over: Option<(PathBuf, String)>) -> Tree {
    let mut tree = Tree { over, ..Tree::default() };
    let base = root.parent().unwrap_or(Path::new(".")).to_path_buf();
    let base_real = std::fs::canonicalize(&base).unwrap_or_else(|_| base.clone());
    let mut seen = HashSet::new();
    let mut stack = vec![];
    visit(root, &base, &base_real, &mut tree, &mut seen, &mut stack);
    tree
}

fn label(path: &Path, base: &Path) -> String {
    path.strip_prefix(base).unwrap_or(path).to_string_lossy().replace('\\', "/")
}

fn visit(
    path: &Path,
    base: &Path,
    base_real: &Path,
    tree: &mut Tree,
    seen: &mut HashSet<PathBuf>,
    stack: &mut Vec<PathBuf>,
) {
    let name = label(path, base);
    tree.files.push(path.to_path_buf());
    let real = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    if stack.contains(&real) {
        let chain: Vec<String> = stack.iter().chain([&real]).map(|p| label(p, base_real)).collect();
        tree.errors.push(
            Problem::error(format!("The includes go round in a loop: {}.", chain.join(" → ")), None).in_file(&name),
        );
        return;
    }
    if !seen.insert(real.clone()) {
        tree.warnings.push(Problem::warning(format!("{name} is included more than once; it is read once."), None));
        return;
    }
    if seen.len() > MAX_FILES {
        tree.errors.push(Problem::error(format!("More than {MAX_FILES} files are included. That is too many."), None));
        return;
    }
    let given = tree.over.as_ref().filter(|(p, _)| p == path).map(|(_, t)| t.clone());
    let text = match given.map_or_else(|| read(path), Ok) {
        Ok(t) => t,
        Err(msg) => {
            tree.errors.push(Problem::error(msg, None).in_file(&name));
            return;
        }
    };
    let def = match parse_def(&text) {
        Ok(d) => d,
        Err(p) => {
            tree.errors.push(p.in_file(&name));
            return;
        }
    };
    let includes = def.include.iter().map(|i| (i.value.clone(), at(i))).collect::<Vec<_>>();
    if !stack.is_empty() && def.title.is_some() {
        tree.warnings.push(
            Problem::warning("Only the main config file sets the title; this one is ignored.", None).in_file(&name),
        );
    }
    tree.parts.push(Part { label: name.clone(), def });

    stack.push(real);
    if !includes.is_empty() && stack.len() > MAX_DEPTH {
        tree.errors
            .push(Problem::error(format!("Includes nest more than {MAX_DEPTH} levels deep."), None).in_file(&name));
        stack.pop();
        return;
    }
    let dir = path.parent().unwrap_or(Path::new(".")).to_path_buf();
    for (raw, pos) in includes {
        match resolve(&raw, &dir, base_real) {
            Err(msg) => tree.errors.push(Problem::error(msg, pos).in_file(&name)),
            Ok(Resolved::Files(files)) => {
                for f in files {
                    visit(&f, base, base_real, tree, seen, stack);
                }
            }
            Ok(Resolved::Glob { pattern, files }) => {
                if files.is_empty() {
                    tree.warnings.push(Problem::warning(format!("`{raw}` matches no files yet."), pos).in_file(&name));
                }
                tree.patterns.push(pattern);
                for f in files {
                    visit(&f, base, base_real, tree, seen, stack);
                }
            }
        }
    }
    stack.pop();
}

enum Resolved {
    Files(Vec<PathBuf>),
    Glob { pattern: String, files: Vec<PathBuf> },
}

/// Turns an include entry into files, or explains why it cannot be used.
fn resolve(raw: &str, dir: &Path, base_real: &Path) -> Result<Resolved, String> {
    let entry = raw.trim();
    if entry.is_empty() {
        return Err("An include entry is empty.".into());
    }
    let rel = Path::new(entry);
    let absolute = rel.is_absolute()
        || entry.starts_with('/')
        || entry.starts_with('\\')
        || entry.as_bytes().get(1) == Some(&b':');
    if absolute
        || rel.components().any(|c| matches!(c, Component::ParentDir | Component::RootDir | Component::Prefix(_)))
    {
        return Err(format!(
            "`{entry}` points outside the config folder. Includes must be paths inside it, like lab/media.yaml."
        ));
    }
    let is_glob = entry.contains(['*', '?', '[']);
    if !is_glob {
        let path = dir.join(rel);
        check_yaml_name(&path, entry)?;
        if !path.exists() {
            return Err(format!("`{entry}` does not exist."));
        }
        inside(&path, base_real, entry)?;
        return Ok(Resolved::Files(vec![path]));
    }
    let pattern = format!("{}/{}", glob::Pattern::escape(&dir.to_string_lossy()), entry.replace('\\', "/"));
    let opts =
        glob::MatchOptions { case_sensitive: true, require_literal_separator: true, require_literal_leading_dot: true };
    let paths = glob::glob_with(&pattern, opts).map_err(|e| format!("`{entry}` is not a valid pattern: {e}."))?;
    let mut files: Vec<PathBuf> = paths
        .filter_map(Result::ok)
        .filter(|p| p.is_file() && is_yaml(p))
        .filter(|p| inside(p, base_real, entry).is_ok())
        .collect();
    files.sort();
    Ok(Resolved::Glob { pattern, files })
}

fn is_yaml(p: &Path) -> bool {
    matches!(p.extension().and_then(|e| e.to_str()), Some("yaml" | "yml"))
}

fn check_yaml_name(p: &Path, entry: &str) -> Result<(), String> {
    if is_yaml(p) { Ok(()) } else { Err(format!("`{entry}` is not a .yaml or .yml file.")) }
}

/// Refuses files that resolve (e.g. through a symlink) to outside the folder.
fn inside(p: &Path, base_real: &Path, entry: &str) -> Result<(), String> {
    let real = std::fs::canonicalize(p).map_err(|e| format!("Cannot read `{entry}`: {e}."))?;
    if real.starts_with(base_real) {
        Ok(())
    } else {
        Err(format!("`{entry}` leads outside the config folder (through a link), so it is not read."))
    }
}

fn read(path: &Path) -> Result<String, String> {
    let meta = std::fs::metadata(path).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => {
            "The file is missing. Yavka keeps showing the last version that worked.".to_string()
        }
        _ => format!("Cannot read the file: {e}."),
    })?;
    if meta.len() as usize > MAX_FILE_BYTES {
        return Err(format!("The file is over {} KB. That is too big for a config.", MAX_FILE_BYTES / 1024));
    }
    let bytes = std::fs::read(path).map_err(|e| format!("Cannot read the file: {e}."))?;
    String::from_utf8(bytes).map_err(|_| "The file is not UTF-8 text.".to_string())
}

/// A cheap summary of everything a load read, to notice changes: file
/// contents and the current matches of every glob.
pub fn fingerprint(files: &[PathBuf], patterns: &[String]) -> blake3::Hash {
    let mut h = blake3::Hasher::new();
    for f in files {
        h.update(f.to_string_lossy().as_bytes());
        match std::fs::read(f) {
            Ok(bytes) if bytes.len() <= MAX_FILE_BYTES => h.update(&bytes),
            Ok(bytes) => h.update(&bytes.len().to_le_bytes()),
            Err(_) => h.update(b"\0missing"),
        };
    }
    for p in patterns {
        h.update(p.as_bytes());
        if let Ok(paths) = glob::glob(p) {
            for path in paths.filter_map(Result::ok) {
                h.update(path.to_string_lossy().as_bytes());
            }
        }
    }
    h.finalize()
}
