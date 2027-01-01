//! The library of the user's models: an object brought in from a file (an IFC object, a drawing in 3D) is copied in a folder, where the Blocks palette
//! finds it again. The folder and the choice to copy are the session's; the application keeps them in its preferences.

use cadcraft_doc::{Drawing, EntityKind};
use serde_json::{Value, json};

use crate::cmd::{CommandSpec, always, bad, str_param};
use crate::{Result, Session};

/// Where the models brought in are copied.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelLibrary {
    pub folder: Option<String>,
    /// Whether they are copied at all.
    pub copy: bool,
    /// A model a person brought in while there was no folder: the application asks for one.
    pub waiting: Option<String>,
}

impl Default for ModelLibrary {
    fn default() -> Self {
        ModelLibrary { folder: None, copy: true, waiting: None }
    }
}

pub(super) fn spec() -> CommandSpec {
    CommandSpec::new("modellibrary", "Model Library", run)
        .params("{folder?: the folder the imported models are copied in, made when its parent is there (\"\": none), copy?: bool, whether they are copied, file?: a model (DWG, DXF, IFC) to copy there now} → {folder, copy, filed?: the copy}")
        .enabled(always)
        .noundo()
}

fn run(s: &mut Session, p: &Value) -> Result<Value> {
    if let Some(folder) = str_param(p, "folder").map(str::trim) {
        let folder = (!folder.is_empty()).then(|| made(folder)).transpose().map_err(|e| bad("modellibrary", e))?;
        s.models.folder = folder;
    }
    if let Some(copy) = p.get("copy") {
        s.models.copy = copy.as_bool().ok_or_else(|| bad("modellibrary", "`copy` must be true or false"))?;
    }
    let filed = match (str_param(p, "file"), &s.models.folder) {
        (None, _) => None,
        (Some(_), None) => return Err(bad("modellibrary", "choose a folder first")),
        (Some(file), Some(folder)) => file_in(folder, file).map_err(|e| bad("modellibrary", e))?,
    };
    if let Some(f) = &filed {
        s.echo(format!("The model is kept in your library: {f}"));
    }
    Ok(json!({ "folder": s.models.folder, "copy": s.models.copy, "filed": filed }))
}

/// Whether the drawing read from a file is a model to keep: it is drawn in 3D and is not a building with its levels.
fn is_model(d: &Drawing) -> bool {
    let solid = |k: &EntityKind| matches!(k, EntityKind::PolyfaceMesh(_) | EntityKind::Face3d(_));
    d.levels.is_empty() && (d.model.iter().any(|e| solid(&e.kind)) || d.blocks.values().any(|b| b.entities.iter().any(|e| solid(&e.kind))))
}

/// Copies the model just read from `path` in the library. What became of it: `{filed}`, `{error}` or `{needsFolder}`; `None` when there is nothing to do.
pub(in crate::cmd) fn keep(s: &mut Session, path: &str, src: &Drawing, person: bool) -> Option<Value> {
    if cfg!(target_arch = "wasm32") || !s.models.copy || !is_model(src) {
        return None;
    }
    let Some(folder) = s.models.folder.clone() else {
        if person {
            s.models.waiting = Some(path.to_string());
        }
        return Some(json!({ "needsFolder": true }));
    };
    match file_in(&folder, path) {
        Ok(None) => None,
        Ok(Some(f)) => {
            s.echo(format!("The model is kept in your library: {f}"));
            Some(json!({ "filed": f }))
        }
        Err(e) => {
            s.echo(format!("The model could not be copied in your library: {e}"));
            Some(json!({ "error": e }))
        }
    }
}

#[cfg(target_arch = "wasm32")]
fn made(_: &str) -> std::result::Result<String, String> {
    Err("paths are not available on the web".into())
}

#[cfg(target_arch = "wasm32")]
fn file_in(_: &str, _: &str) -> std::result::Result<Option<String>, String> {
    Err("paths are not available on the web".into())
}

/// The folder `path`, made when only its last part is missing.
#[cfg(not(target_arch = "wasm32"))]
fn made(path: &str) -> std::result::Result<String, String> {
    crate::file_access::check_write(path)?;
    let dir = std::path::Path::new(path);
    if path.chars().any(char::is_control) || !dir.is_absolute() {
        return Err(format!("{path}: give the whole path of a folder"));
    }
    if !dir.is_dir() {
        std::fs::create_dir(dir).map_err(|e| format!("{path}: {e}"))?;
    }
    Ok(path.to_string())
}

/// Copies `file` in `folder` under its name, or its name and a number when another file has it: nothing is ever replaced. `None` when it is already there.
#[cfg(not(target_arch = "wasm32"))]
fn file_in(folder: &str, file: &str) -> std::result::Result<Option<String>, String> {
    use std::io::Write;
    use std::path::Path;
    /// The most names tried.
    const NAMES: usize = 1000;
    let (dir, from) = (Path::new(folder), Path::new(file));
    crate::file_access::check_read(from)?;
    crate::file_access::check_write(dir)?;
    if !dir.is_dir() {
        return Err(format!("{folder}: the folder is not there"));
    }
    let whole = |p: &Path| p.canonicalize().ok();
    if from.parent().and_then(whole).is_some_and(|p| Some(p) == whole(dir)) {
        return Ok(None);
    }
    let max = crate::cmd::file::MAX_DRAWING_BYTES;
    let bytes = crate::capped_read::read_capped(from, max).map_err(|e| format!("{file}: {e}"))?;
    let part = |p: Option<&std::ffi::OsStr>| p.map(|x| x.to_string_lossy().into_owned()).unwrap_or_default();
    let (stem, ext) = (part(from.file_stem()), part(from.extension()));
    for n in 1..=NAMES {
        let to = dir.join(if n == 1 { format!("{stem}.{ext}") } else { format!("{stem} {n}.{ext}") });
        crate::file_access::check_write(&to)?;
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&to) {
            Ok(mut f) => {
                if let Err(e) = f.write_all(&bytes) {
                    // Only the file just made here.
                    drop(f);
                    let _ = std::fs::remove_file(&to);
                    return Err(format!("{}: {e}", to.display()));
                }
                return Ok(Some(to.to_string_lossy().into_owned()));
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                let same = std::fs::metadata(&to).is_ok_and(|m| m.len() == bytes.len() as u64)
                    && crate::capped_read::read_capped(&to, max).is_ok_and(|b| b == bytes);
                if same {
                    return Ok(None);
                }
            }
            Err(e) => return Err(format!("{}: {e}", to.display())),
        }
    }
    Err(format!("{stem}: too many files of this name"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A model goes in the folder once; another one of the same name goes beside it, and neither is replaced.
    #[test]
    fn a_model_is_copied_once_and_nothing_is_replaced() {
        let base = std::env::temp_dir().join(format!("cadcraft-models-{}", std::process::id()));
        let (a, b, kept) = (base.join("a"), base.join("b"), base.join("kept"));
        [&a, &b].iter().for_each(|d| std::fs::create_dir_all(d).unwrap());
        std::fs::write(a.join("tub.ifc"), b"one").unwrap();
        std::fs::write(b.join("tub.ifc"), b"two").unwrap();
        let text = |p: std::path::PathBuf| p.to_string_lossy().into_owned();
        let mut s = Session::new();
        let mut file = |from: &std::path::Path| {
            s.execute("modellibrary", &json!({ "folder": text(kept.clone()), "file": text(from.join("tub.ifc")) })).unwrap()["filed"].clone()
        };
        let first = file(&a);
        assert!(first.is_string());
        assert!(file(&a).is_null(), "already there");
        let second = file(&b);
        assert!(second.is_string() && second != first);
        assert!(file(&kept).is_null(), "taken from the library itself");
        assert_eq!(std::fs::read(first.as_str().unwrap()).unwrap(), b"one");
        assert_eq!(std::fs::read(second.as_str().unwrap()).unwrap(), b"two");
        assert_eq!(std::fs::read_dir(&kept).unwrap().count(), 2);
        // A folder that is gone is said, not made again elsewhere.
        std::fs::remove_dir_all(&kept).unwrap();
        assert!(file_in(&text(kept), &text(a.join("tub.ifc"))).is_err());
        std::fs::remove_dir_all(&base).unwrap();
    }
}
