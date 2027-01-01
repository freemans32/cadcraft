//! Saving to the user's own files, as on the desktop, in browsers that let a page do so (Chrome,
//! Edge, Chromium, Brave… on Windows, Linux and macOS): Open and Save As show the system's file
//! dialogs, and CADCraft keeps the file it was given, so Save writes the drawing back into it
//! instead of downloading a new copy. Firefox and Safari don't let a page do this: they keep the
//! downloads ([`crate::download`]), and these functions are not installed there ([`supported`]).
//!
//! The browser's API is reached through `js_sys::Reflect` (no handwritten JavaScript).

use std::cell::RefCell;
use std::collections::HashMap;

use cadcraft_engine::cmd::file::Delivery;
use wasm_bindgen::{JsCast as _, JsValue};
use wasm_bindgen_futures::JsFuture;
use web_sys::js_sys::{self, Array, Object, Reflect};

/// A file the user gave CADCraft, by its name (lower case). `fresh`: just chosen in a Save As
/// dialog, so the next save under that name writes it even when it isn't a drawing.
struct Given {
    handle: JsValue,
    fresh: bool,
}

thread_local! {
    static GIVEN: RefCell<HashMap<String, Given>> = RefCell::new(HashMap::new());
    /// Messages for the status bar, shown on the app's next frame ([`take_notices`]).
    static NOTICES: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    /// Drawings given since the last frame, for File ▸ Open Recent ([`take_recent`]).
    static RECENT: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

/// The browser's database where the files given are kept between visits, by name, for File ▸
/// Open Recent.
const DB: &str = "cadcraft-files";
const STORE: &str = "handles";

/// Whether this browser lets the page show the system's file dialogs and write the files chosen.
pub fn supported() -> bool {
    web_sys::window().is_some_and(|w| Reflect::has(&w, &"showSaveFilePicker".into()).unwrap_or(false))
}

/// Keep the file `handle` the user gave under its name, so saving under that name writes it.
pub fn remember(name: &str, handle: JsValue, fresh: bool) {
    GIVEN.with(|g| g.borrow_mut().insert(name.to_lowercase(), Given { handle: handle.clone(), fresh }));
    if is_drawing(name) {
        RECENT.with(|r| r.borrow_mut().push(name.to_string()));
        let name = name.to_string();
        wasm_bindgen_futures::spawn_local(async move {
            if let Err(e) = keep(&name, &handle).await {
                log::warn!("{name} was not kept for Open Recent: {}", js_error(&e));
            }
        });
    }
}

/// Whether the user gave the file `name` (Save writes it back).
pub fn given(name: &str) -> bool {
    GIVEN.with(|g| g.borrow().contains_key(&name.to_lowercase()))
}

/// The drawings given since the last frame, for File ▸ Open Recent.
pub fn take_recent() -> Vec<String> {
    RECENT.with(|r| std::mem::take(&mut *r.borrow_mut()))
}

/// Call method `name` of `obj` with `args` (no promise).
fn call_now(obj: &JsValue, name: &str, args: &Array) -> Result<JsValue, JsValue> {
    let f: js_sys::Function = Reflect::get(obj, &name.into())?.dyn_into()?;
    f.apply(obj, args)
}

/// Wait for a database request: its result, or its error.
async fn finished(req: &JsValue) -> Result<JsValue, JsValue> {
    let promise = js_sys::Promise::new(&mut |resolve, reject| {
        let (ok, err) = (req.clone(), req.clone());
        // ponytail: the callback that never runs stays allocated (a few bytes per request).
        let on_ok = wasm_bindgen::closure::Closure::once_into_js(move || {
            let _ = resolve.call1(&JsValue::NULL, &Reflect::get(&ok, &"result".into()).unwrap_or(JsValue::UNDEFINED));
        });
        let on_err = wasm_bindgen::closure::Closure::once_into_js(move || {
            let _ = reject.call1(&JsValue::NULL, &Reflect::get(&err, &"error".into()).unwrap_or(JsValue::UNDEFINED));
        });
        let _ = Reflect::set(req, &"onsuccess".into(), &on_ok);
        let _ = Reflect::set(req, &"onerror".into(), &on_err);
    });
    JsFuture::from(promise).await
}

/// The object store of the database, for reading or for writing.
async fn store(mode: &str) -> Result<JsValue, JsValue> {
    let window: JsValue = web_sys::window().ok_or_else(|| JsValue::from_str("no browser window"))?.into();
    let factory = Reflect::get(&window, &"indexedDB".into())?;
    let req = call_now(&factory, "open", &Array::of2(&DB.into(), &1.into()))?;
    let made = req.clone();
    let upgrade = wasm_bindgen::closure::Closure::<dyn FnMut()>::new(move || {
        if let Ok(db) = Reflect::get(&made, &"result".into()) {
            let _ = call_now(&db, "createObjectStore", &Array::of1(&STORE.into()));
        }
    });
    Reflect::set(&req, &"onupgradeneeded".into(), upgrade.as_ref())?;
    let db = finished(&req).await;
    drop(upgrade);
    let tx = call_now(&db?, "transaction", &Array::of2(&STORE.into(), &mode.into()))?;
    call_now(&tx, "objectStore", &Array::of1(&STORE.into()))
}

/// Keep the file `handle` in the browser's database under `name`.
async fn keep(name: &str, handle: &JsValue) -> Result<(), JsValue> {
    let store = store("readwrite").await?;
    finished(&call_now(&store, "put", &Array::of2(handle, &name.to_lowercase().into()))?).await.map(|_| ())
}

/// Open again the drawing `name` the user gave in an earlier visit (File ▸ Open Recent): the
/// browser asks whether CADCraft may use it again, then it is read in the background (`inbox`).
pub fn open_recent(inbox: crate::upload::Inbox, name: &str) -> bool {
    let name = name.to_string();
    wasm_bindgen_futures::spawn_local(async move {
        let handle = match store("readonly").await.and_then(|s| call_now(&s, "get", &Array::of1(&name.to_lowercase().into()))) {
            Ok(req) => finished(&req).await.ok().filter(|h| !h.is_undefined() && !h.is_null()),
            Err(_) => None,
        };
        let Some(handle) = handle else {
            return notice(format!("{name}: the browser no longer knows this file; open it with File > Open."));
        };
        let options = Object::new();
        let _ = Reflect::set(&options, &"mode".into(), &"readwrite".into());
        let allowed = call(&handle, "requestPermission", &Array::of1(&options)).await.ok().and_then(|s| s.as_string());
        if allowed.as_deref() != Some("granted") {
            return notice(format!("{name}: access to the file was not allowed."));
        }
        match file_of(&handle).await {
            Ok(file) => {
                remember(&file.name(), handle, false);
                inbox.read_file(file);
            }
            Err(e) => notice(format!("{name} could not be read: {}", js_error(&e))),
        }
    });
    true
}

/// The messages to show since the last frame.
pub fn take_notices() -> Vec<String> {
    NOTICES.with(|n| std::mem::take(&mut *n.borrow_mut()))
}

fn notice(s: String) {
    NOTICES.with(|n| n.borrow_mut().push(s));
}

fn is_drawing(name: &str) -> bool {
    let n = name.to_lowercase();
    n.ends_with(".dwg") || n.ends_with(".dxf")
}

/// The extension of `name`, without the dot, in lower case.
fn extension(name: &str) -> Option<String> {
    name.rsplit_once('.').map(|(_, e)| e.to_lowercase()).filter(|e| !e.is_empty() && !e.contains('/'))
}

/// The file types the Save As dialog offers for `name`: a drawing can be DWG or DXF (its own
/// first), anything else only its own type.
fn save_types(name: &str) -> Vec<String> {
    match extension(name) {
        Some(e) if e == "dwg" => vec!["dwg".into(), "dxf".into(), "ifc".into()],
        Some(e) if e == "dxf" => vec!["dxf".into(), "dwg".into(), "ifc".into()],
        Some(e) => vec![e],
        None => Vec::new(),
    }
}

fn file_type(ext: &str) -> Result<JsValue, JsValue> {
    let accept = Object::new();
    Reflect::set(&accept, &"application/octet-stream".into(), &Array::of1(&format!(".{ext}").into()))?;
    let t = Object::new();
    Reflect::set(&t, &"description".into(), &format!("{} file", ext.to_uppercase()).into())?;
    Reflect::set(&t, &"accept".into(), &accept)?;
    Ok(t.into())
}

/// Call method `name` of `obj` with `args` and wait for the promise it returns.
async fn call(obj: &JsValue, name: &str, args: &Array) -> Result<JsValue, JsValue> {
    let f: js_sys::Function = Reflect::get(obj, &name.into())?.dyn_into()?;
    let promise: js_sys::Promise = f.apply(obj, args)?.dyn_into()?;
    JsFuture::from(promise).await
}

/// The dialog was closed without choosing a file.
fn cancelled(e: &JsValue) -> bool {
    Reflect::get(e, &"name".into()).ok().and_then(|n| n.as_string()).as_deref() == Some("AbortError")
}

fn js_error(e: &JsValue) -> String {
    Reflect::get(e, &"message".into()).ok().and_then(|m| m.as_string()).or_else(|| e.as_string()).unwrap_or_else(|| format!("{e:?}"))
}

/// Show the system's Save As dialog suggesting `name`; the file chosen, `None` when cancelled.
async fn save_dialog(name: &str) -> Result<Option<JsValue>, JsValue> {
    let window: JsValue = web_sys::window().ok_or_else(|| JsValue::from_str("no browser window"))?.into();
    let options = Object::new();
    Reflect::set(&options, &"suggestedName".into(), &name.into())?;
    let types = Array::new();
    for ext in save_types(name) {
        types.push(&file_type(&ext)?);
    }
    if types.length() > 0 {
        Reflect::set(&options, &"types".into(), &types)?;
        Reflect::set(&options, &"excludeAcceptAllOption".into(), &true.into())?;
    }
    match call(&window, "showSaveFilePicker", &Array::of1(&options)).await {
        Ok(handle) => Ok(Some(handle)),
        Err(e) if cancelled(&e) => Ok(None),
        Err(e) => Err(e),
    }
}

/// Show the system's Open dialog for the files OPEN reads (`accept`: ".dxf,.dwg…"); the files
/// chosen, `None` when cancelled.
pub async fn open_dialog(accept: &str, multiple: bool) -> Result<Option<Vec<JsValue>>, JsValue> {
    let window: JsValue = web_sys::window().ok_or_else(|| JsValue::from_str("no browser window"))?.into();
    let exts = Array::new();
    for e in accept.split(',').map(str::trim).filter(|e| e.starts_with('.')) {
        exts.push(&e.into());
    }
    let mime = Object::new();
    Reflect::set(&mime, &"application/octet-stream".into(), &exts)?;
    let t = Object::new();
    Reflect::set(&t, &"description".into(), &"CADCraft".into())?;
    Reflect::set(&t, &"accept".into(), &mime)?;
    let options = Object::new();
    Reflect::set(&options, &"types".into(), &Array::of1(&t))?;
    Reflect::set(&options, &"multiple".into(), &multiple.into())?;
    match call(&window, "showOpenFilePicker", &Array::of1(&options)).await {
        Ok(list) => Ok(Some(Array::from(&list).iter().collect())),
        Err(e) if cancelled(&e) => Ok(None),
        Err(e) => Err(e),
    }
}

/// The file behind `handle`, to read.
pub async fn file_of(handle: &JsValue) -> Result<web_sys::File, JsValue> {
    call(handle, "getFile", &Array::new()).await?.dyn_into::<web_sys::File>()
}

fn name_of(handle: &JsValue) -> Option<String> {
    Reflect::get(handle, &"name".into()).ok().and_then(|n| n.as_string())
}

/// Write `bytes` into the file `handle` (the browser asks once whether the page may change it).
async fn write(handle: &JsValue, bytes: &[u8]) -> Result<(), JsValue> {
    let stream = call(handle, "createWritable", &Array::new()).await?;
    let written = async {
        call(&stream, "write", &Array::of1(&js_sys::Uint8Array::from(bytes))).await?;
        call(&stream, "close", &Array::new()).await
    }
    .await;
    if written.is_err() {
        // Leaves the file as it was.
        let _ = call(&stream, "abort", &Array::new()).await;
    }
    written.map(|_| ())
}

/// The engine's file delivery ([`cadcraft_engine::cmd::file::set_deliver`]): `name` is written into
/// the file the user gave under that name (opened, or chosen in Save As); a drawing never given, or
/// another file (a PDF, a picture, a take-off) not just chosen, asks where with the Save As dialog.
/// Where the browser refuses, the file is downloaded as before.
pub fn deliver(name: &str, mime: &str, bytes: &[u8], delivery: Delivery) -> Result<(), String> {
    if name.trim().is_empty() {
        return Err("a file name is required".into());
    }
    let given = GIVEN.with(|g| {
        let mut g = g.borrow_mut();
        let entry = g.get_mut(&name.to_lowercase()).filter(|e| e.fresh || is_drawing(name))?;
        entry.fresh = false;
        Some(entry.handle.clone())
    });
    let (name, mime, bytes) = (name.to_string(), mime.to_string(), bytes.to_vec());
    wasm_bindgen_futures::spawn_local(async move {
        let handle = match given {
            Some(h) => Some(h),
            None => match save_dialog(&name).await {
                Ok(Some(h)) => {
                    let chosen = name_of(&h).unwrap_or_else(|| name.clone());
                    remember(&chosen, h.clone(), false);
                    Some(h)
                }
                // A drawing is not lost: the save was already counted, so it is downloaded.
                Ok(None) if is_drawing(&name) => {
                    notice(format!("{name}: the Save As dialog was cancelled; the drawing was downloaded instead."));
                    None
                }
                Ok(None) => return,
                Err(e) => {
                    log::warn!("Save As dialog refused ({}); downloading {name}", js_error(&e));
                    None
                }
            },
        };
        match handle {
            Some(h) => match write(&h, &bytes).await {
                Ok(()) => notice(format!("Saved {}.", name_of(&h).unwrap_or(name))),
                Err(e) if cancelled(&e) => fall_back(&name, &mime, &bytes, delivery, "writing the file was not allowed"),
                Err(e) => fall_back(&name, &mime, &bytes, delivery, &js_error(&e)),
            },
            None => {
                if let Err(e) = crate::download::download(&name, &mime, &bytes, delivery) {
                    notice(format!("{name} could not be saved: {e}"));
                }
            }
        }
    });
    Ok(())
}

/// The file could not be written: it is downloaded, and the status bar says why.
fn fall_back(name: &str, mime: &str, bytes: &[u8], delivery: Delivery, why: &str) {
    match crate::download::download(name, mime, bytes, delivery) {
        Ok(()) => notice(format!("{name} could not be written ({why}); it was downloaded instead.")),
        Err(e) => notice(format!("{name} could not be saved: {why}; {e}")),
    }
}

/// The app's file dialogs ([`cadcraft_ui_egui::Services::start_pick`]): Save As shows the system's
/// dialog and answers with the name of the file chosen, which the save then writes; Open, the PDF
/// and the picture pickers read the files chosen in the background (`inbox`) and answer nothing.
pub fn start_pick(inbox: crate::upload::Inbox) -> cadcraft_ui_egui::StartPick {
    Box::new(move |pick, done| match pick {
        cadcraft_ui_egui::Pick::Save(name) | cadcraft_ui_egui::Pick::PlotStyleSave(name) => wasm_bindgen_futures::spawn_local(async move {
            match save_dialog(&name).await {
                Ok(Some(h)) => {
                    let chosen = name_of(&h).unwrap_or(name);
                    remember(&chosen, h, true);
                    done(Some(chosen));
                }
                Ok(None) => done(None),
                // No dialog (the browser refused it): saved under the suggested name, downloaded.
                Err(e) => {
                    log::warn!("Save As dialog refused: {}", js_error(&e));
                    done(Some(name));
                }
            }
        }),
        cadcraft_ui_egui::Pick::Open => {
            inbox.open_with_dialog();
            done(None);
        }
        cadcraft_ui_egui::Pick::Pdf => {
            inbox.pick_pdf();
            done(None);
        }
        cadcraft_ui_egui::Pick::PlotStyleOpen => {
            inbox.pick_plot_style();
            done(None);
        }
        cadcraft_ui_egui::Pick::Catalogue => {
            inbox.pick_catalogue();
            done(None);
        }
        cadcraft_ui_egui::Pick::Image => {
            inbox.pick_image();
            done(None);
        }
        cadcraft_ui_egui::Pick::Lisp(_) | cadcraft_ui_egui::Pick::Pgp(_) | cadcraft_ui_egui::Pick::Folder => done(None),
    })
}

/// The drawings the system's file manager opened with CADCraft installed as an application (a
/// double click on a `.dwg`): read in the background (`inbox`) and kept, so Save writes them back.
pub fn take_launched_files(inbox: crate::upload::Inbox) {
    let Some(queue) = web_sys::window().and_then(|w| Reflect::get(&w, &"launchQueue".into()).ok()).filter(|q| !q.is_undefined()) else {
        return;
    };
    let consumer = wasm_bindgen::closure::Closure::<dyn FnMut(JsValue)>::new(move |params: JsValue| {
        let Ok(files) = Reflect::get(&params, &"files".into()) else { return };
        for handle in Array::from(&files).iter() {
            let inbox = inbox.clone();
            wasm_bindgen_futures::spawn_local(async move {
                match file_of(&handle).await {
                    Ok(file) => {
                        remember(&file.name(), handle, false);
                        inbox.read_file(file);
                    }
                    Err(e) => notice(format!("A file could not be read: {}", js_error(&e))),
                }
            });
        }
    });
    if call_now(&queue, "setConsumer", &Array::of1(consumer.as_ref())).is_ok() {
        // Called for every launch while the page lives.
        consumer.forget();
    }
}
