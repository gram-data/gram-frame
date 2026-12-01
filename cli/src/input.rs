//! Where the text to check comes from: files, directories, standard input, or an inline expression.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

/// One document to lower, with the name it is reported under.
pub struct Source {
    pub path: String,
    pub text: String,
}

/// Gather the documents named by the arguments. A problem reading one is printed and recorded in `failed`;
/// the others are still returned.
pub fn collect(paths: &[PathBuf], expression: Option<&str>, failed: &mut bool) -> Vec<Source> {
    if let Some(text) = expression {
        return vec![Source { path: "-e".into(), text: text.into() }];
    }
    if paths.is_empty() {
        let mut text = String::new();
        return match std::io::stdin().read_to_string(&mut text) {
            Ok(_) => vec![Source { path: "-".into(), text }],
            Err(e) => {
                eprintln!("gram-frame: standard input: {e}");
                *failed = true;
                Vec::new()
            }
        };
    }
    let mut out = Vec::new();
    for p in paths {
        match fs::metadata(p) {
            Ok(m) if m.is_dir() => walk(p, &mut out, failed),
            Ok(_) => read(p, &mut out, failed),
            Err(e) => {
                eprintln!("gram-frame: {}: {e}", p.display());
                *failed = true;
            }
        }
    }
    out
}

fn read(path: &Path, out: &mut Vec<Source>, failed: &mut bool) {
    match fs::read_to_string(path) {
        Ok(text) => out.push(Source { path: path.display().to_string(), text }),
        Err(e) => {
            eprintln!("gram-frame: {}: {e}", path.display());
            *failed = true;
        }
    }
}

/// Visit a directory in lexicographic order, skipping hidden entries and symbolic links.
fn walk(dir: &Path, out: &mut Vec<Source>, failed: &mut bool) {
    let entries = match fs::read_dir(dir) {
        Ok(e) => e,
        Err(e) => {
            eprintln!("gram-frame: {}: {e}", dir.display());
            *failed = true;
            return;
        }
    };
    let mut entries: Vec<_> = entries.filter_map(Result::ok).collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        if e.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        let Ok(kind) = e.file_type() else { continue };
        let path = e.path();
        if kind.is_dir() {
            walk(&path, out, failed);
        } else if kind.is_file() && path.extension().is_some_and(|x| x == "gram") {
            read(&path, out, failed);
        }
    }
}
