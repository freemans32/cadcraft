//! CADCraft file formats: DXF/DWG read, SVG/SVGZ import, PDF page conversion and SVG/PNG/JPEG/PDF plotting.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![forbid(unsafe_code)]

/// What a DXF file holds that CADCraft doesn't model, kept and written back (#528).
mod dxf_raw;

/// Annotative text, MText and dimensions: AutoCAD's annotation scale contexts.
mod dxf_anno;
/// XCLIP boundaries as SPATIAL_FILTER objects.
mod dxf_clip;
mod dxf_ext;
mod dxf_field;
mod dxf_image;
mod dxf_kept;
mod dxf_layer_states;
mod dxf_mleader;
mod dxf_read;
mod dxf_table;
/// PDF underlays (PDFUNDERLAY, PDFDEFINITION).
mod dxf_underlay;
mod dxf_write;
mod ifc_read;
mod dxf_xref;
pub mod pdf;
pub mod pdf_layers;
pub mod pdf_read;
/// PDF pages read for PDF underlays (PDFATTACH).
pub mod pdf_underlay;
pub mod plotstyle_file;
pub mod plotter;
/// System printers as plot devices, through craft-print.
pub mod printers;
/// Raster image files (PNG, JPEG, BMP, TIFF) decoded to pixels.
pub mod raster;
/// Open → save → reopen comparison and the real-file corpus harness (gaps FF1, FF5).
pub mod roundtrip;
/// Excel workbooks read as plain tables, for the catalogues the user imports.
pub mod sheet_file;
pub mod svg;
mod svg_read;
/// PDF underlays drawn on plots.
mod underlay_plot;

/// Multilines and their styles (MLINE, MLINESTYLE).
mod dxf_mline;

use cadcraft_doc::read_control::{ReadControl, ReadStage};
use cadcraft_doc::{Drawing, Space};
use cadcraft_geom::Bounds2;
use std::path::{Path, PathBuf};

pub use cadcraft_doc::Format;
pub use craft_dxf::Version;

pub use dxf_raw::{ObjectRecord, object_records};
pub use dxf_read::entity_from_groups;
pub use dxf_write::{
    DWG_MAX_LINETYPE_ELEMENTS, DanglingBlockRef, dangling_block_refs, dwg_compat_lost, dwg_notes, dxf_compat_lost, entity_groups, entity_sub_record,
    proxies_lost,
};
pub use pdf::{PdfOptions, pdf, plot};

/// How a drawing is saved as DXF or DWG.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SaveOptions {
    /// The file version; `None` saves in the drawing's own version ([`save_version`]).
    pub version: Option<Version>,
    /// Binary instead of ASCII DXF (DXF only; DWG is always binary).
    pub binary: bool,
}

/// The version a drawing is saved in when none is asked for: the version of the file it was
/// read from (`$ACADVER`, the nearest one CADCraft writes), and 2018 for a new drawing.
pub fn save_version(d: &Drawing) -> Version {
    d.header.get("ACADVER").and_then(cadcraft_doc::HVal::as_str).and_then(Version::for_acadver).unwrap_or_default()
}

#[derive(Debug, thiserror::Error)]
pub enum IoError {
    #[error("{0}")]
    Format(String),
    #[error("unsupported file type `{0}`")]
    Unsupported(String),
    /// The read was stopped through its [`ReadControl`] ([`read_controlled`]).
    #[error("the read was cancelled")]
    Cancelled,
}

pub type Result<T> = std::result::Result<T, IoError>;

/// Restore CADCraft's public diagnostics after the shared byte bridge supplies generic wording.
fn cadcraft_dwg_message(message: &str) -> String {
    message
        .replace("accepted by this bridge", "CADCraft opens")
        .replace("types this bridge can't preserve", "types CADCraft doesn't keep")
        .replace("this bridge writes", "CADCraft writes")
        .replace("accepted for DWG conversion", "CADCraft converts to DWG")
}

fn dwg_error(message: String) -> IoError {
    IoError::Format(cadcraft_dwg_message(&message))
}

/// How a program runs the DWG reader and writer in a child process (`craft_dwg::worker`).
pub mod dwg_worker {
    pub use craft_dwg::{WORKER_ARG, allow_in_process, serve_if_asked, use_own_worker};
    #[cfg(all(not(target_arch = "wasm32"), not(all(target_os = "freebsd", target_arch = "aarch64"))))]
    pub use craft_dwg::{crash_worker_for_test, use_worker};
}

fn ext(name: impl AsRef<Path>) -> String {
    name.as_ref().extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default()
}

/// Read a drawing; the format comes from the content (DXF ASCII/binary, DWG) or the name
/// (SVG and gzip-compressed SVGZ).
pub fn read(bytes: &[u8], name: impl AsRef<Path>) -> Result<Drawing> {
    read_source(bytes, name.as_ref()).map(|(d, _)| d)
}

/// [`read`] for a read on another thread (#3830): its stages go to `control`, and once `control`
/// is cancelled it stops at its next check with [`IoError::Cancelled`]. A DXF is checked between
/// sections, every few hundred records and between the passes that put the drawing together; a
/// DWG's conversion can't be stopped once it runs, so it is checked before and after.
pub fn read_controlled(bytes: &[u8], name: impl AsRef<Path>, control: &ReadControl) -> Result<Drawing> {
    read_source_with(bytes, name.as_ref(), control).map(|(d, _)| d)
}

/// [`read`], also returning the DXF rendition a DWG was read through (`None` for other files),
/// which the round-trip harness counts.
pub(crate) fn read_source(bytes: &[u8], name: &Path) -> Result<(Drawing, Option<Vec<u8>>)> {
    read_source_with(bytes, name, &ReadControl::default())
}

#[cfg(test)]
thread_local! {
    /// Tests: cancel the read while its DWG is converted, which can't be stopped from inside.
    pub(crate) static CANCEL_IN_DECODE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// [`read_source`] with a [`ReadControl`] ([`read_controlled`]).
fn read_source_with(bytes: &[u8], name: &Path, control: &ReadControl) -> Result<(Drawing, Option<Vec<u8>>)> {
    let stop = || if control.cancelled() { Err(IoError::Cancelled) } else { Ok(()) };
    stop()?;
    if craft_dwg::is_dwg(bytes) {
        control.stage(ReadStage::ConvertingDwg);
        let decoded = craft_dwg::decode(bytes, craft_dwg::Limits::DEFAULT);
        #[cfg(test)]
        if CANCEL_IN_DECODE.with(std::cell::Cell::get) {
            control.cancel();
        }
        // A cancel that came while the DWG was converted wins over the conversion's own failure.
        stop()?;
        let (dxf, notes) = decoded.map_err(dwg_error)?;
        let mut d = dxf_read::read_with_origin(&dxf, true, control).map_err(|e| match e {
            IoError::Cancelled => IoError::Cancelled,
            e => IoError::Format(format!("{e} (in the DXF converted from this DWG)")),
        })?;
        // As for the other formats below: a cancel after the reader's last check is still a cancel.
        stop()?;
        sheet_viewport_first(&mut d);
        d.read_notes = notes.into_iter().map(|note| cadcraft_dwg_message(&note)).collect();
        return Ok((d, Some(dxf)));
    }
    let d = match (Format::from_path(name), ext(name).as_str()) {
        (Some(Format::Svg | Format::Svgz), _) => svg_read::read(bytes),
        _ if ifc_read::is_ifc(bytes) => ifc_read::read(bytes),
        (Some(Format::Dxf), _) => dxf_read::read_with_origin(bytes, false, control),
        (_, e) if bytes.len() > 4 => dxf_read::read_with_origin(bytes, false, control).map_err(|err| match err {
            IoError::Cancelled => IoError::Cancelled,
            _ => IoError::Unsupported(e.to_string()),
        }),
        (_, e) => Err(IoError::Unsupported(e.to_string())),
    }?;
    stop()?;
    Ok((d, None))
}

/// A drawing from the DXF rendition the DWG reader made of a DWG: read, then with the reader's
/// viewport numbering put right ([`sheet_viewport_first`]). Only DWG goes through here; a DXF
/// file keeps its own ids.
#[cfg(test)]
fn read_dwg_rendition(dxf: &[u8]) -> Result<Drawing> {
    let mut d = dxf_read::read_with_origin(dxf, true, &ReadControl::default()).map_err(|e| IoError::Format(format!("{e} (in the DXF converted from this DWG)")))?;
    sheet_viewport_first(&mut d);
    Ok(d)
}

/// Whether viewport `v` shows the sheet itself: its view is its own rectangle on paper (same
/// centre and height), within a millionth of its height (at least of one paper unit).
fn shows_itself(v: &cadcraft_doc::Viewport) -> bool {
    let tol = 1e-6 * v.height.abs().max(1.0);
    (v.view_center.x - v.center.x).abs() <= tol && (v.view_center.y - v.center.y).abs() <= tol && (v.view_height - v.height).abs() <= tol
}

/// A DWG stores no viewport ids, and the DWG reader numbers a layout's viewports itself: when the
/// layout lists no viewports it takes the layout's last active viewport for the sheet (id 1),
/// though that is the floating viewport a user last worked in. The sheet would then not be drawn,
/// its model view would be skipped, and the sheet's own outline would be drawn and plotted as a
/// viewport. AutoCAD's sheet viewport comes first in the layout and shows the sheet itself (its
/// view is its own rectangle on paper): where the first viewport is such and the one numbered 1
/// isn't, the two swap ids.
fn sheet_viewport_first(d: &mut Drawing) {
    for l in &mut d.layouts {
        let vps: Vec<(cadcraft_doc::Handle, u32, bool)> = l
            .entities
            .iter()
            .filter_map(|e| match &e.kind {
                cadcraft_doc::EntityKind::Viewport(v) => Some((e.handle, v.id, shows_itself(v))),
                _ => None,
            })
            .collect();
        let Some(&(first, first_id, true)) = vps.first() else { continue };
        let Some(&(one, _, false)) = vps.iter().find(|(_, id, _)| *id == 1) else { continue };
        if first_id == 1 {
            continue;
        }
        for (h, id) in [(first, 1), (one, first_id)] {
            l.entities.modify(h, |e| {
                if let cadcraft_doc::EntityKind::Viewport(v) = &mut e.kind {
                    v.id = id;
                }
            });
        }
    }
}

/// Write a drawing in the format chosen by the name's extension. Images (PNG, JPEG, SVG, PDF) show
/// model space fitted to its extents. DXF and DWG are written in the drawing's version
/// ([`save_version`]), DXF as ASCII.
pub fn write(d: &Drawing, name: impl AsRef<Path>) -> Result<Vec<u8>> {
    write_framed(d, name, None)
}

/// The drawing as a DXF to recover it from after a crash, in its own version: as [`write`] makes it,
/// but with what a save of that version leaves out where the file can hold it all the same (#4870).
pub fn write_recovery(d: &Drawing) -> Result<Vec<u8>> {
    let version = save_version(d);
    match dxf_write::recovery_tags(d, version) {
        Some(tags) if version.utf8() => Ok(craft_dxf::write_ascii_as(&tags, true).into_bytes()),
        Some(tags) => Ok(craft_dxf::write_ascii_in(&tags, &dxf_write::code_page(d, version))),
        None => write(d, "recovery.dxf"),
    }
}

/// Like [`write`], with the DXF/DWG version and binary DXF chosen by `opts`. Binary applies to
/// DXF only; asking for it with another format is an error.
pub fn write_with(d: &Drawing, name: impl AsRef<Path>, opts: &SaveOptions) -> Result<Vec<u8>> {
    let name = name.as_ref();
    let version = opts.version.unwrap_or_else(|| save_version(d));
    match Format::from_path(name) {
        Some(Format::Dxf) => {
            let tags = dxf_write::tags(d, version);
            // Before 2007 the text is in the code page the header declares.
            let code_page = dxf_write::code_page(d, version);
            Ok(match (opts.binary, version.utf8()) {
                (true, true) => craft_dxf::write_binary(&tags, true).map_err(|e| IoError::Format(e.to_string()))?,
                (true, false) => craft_dxf::write_binary_in(&tags, &code_page).map_err(|e| IoError::Format(e.to_string()))?,
                (false, true) => craft_dxf::write_ascii_as(&tags, true).into_bytes(),
                (false, false) => craft_dxf::write_ascii_in(&tags, &code_page),
            })
        }
        // The DWG bridge reads our R2000 DXF and writes the DWG at the version asked for. Without
        // one, at least 2004: R2000 DWG has no true colours, transparency, table styles or
        // gradients, so a drawing from an R2000 DXF doesn't lose them by default.
        Some(Format::Dwg | Format::Dwt) if !opts.binary => {
            write_dwg(d, opts.version.unwrap_or_else(|| version.max(Version::R2004))).map(|(dwg, _)| dwg)
        }
        _ if opts.binary => Err(IoError::Format(format!("binary output is for DXF files, not `{}`", ext(name)))),
        _ => write_framed(d, name, None),
    }
}

/// [`write_with`], also returning what the file leaves out of the drawing: for a DWG, how many
/// records of each DXF type the DWG writer can't write (other programs' custom entities and
/// objects); for other formats, nothing.
pub fn write_noted(d: &Drawing, name: impl AsRef<Path>, opts: &SaveOptions) -> Result<(Vec<u8>, craft_dwg::Unwritten)> {
    let name = name.as_ref();
    if matches!(Format::from_path(name), Some(Format::Dwg | Format::Dwt)) && !opts.binary {
        return write_dwg(d, opts.version.unwrap_or_else(|| save_version(d).max(Version::R2004)));
    }
    write_with(d, name, opts).map(|b| (b, craft_dwg::Unwritten::new()))
}

/// The DWG bridge reads our R2000 DXF and writes the DWG at `version`, in the DWG worker when
/// there is one. The objects CADCraft keeps without modelling them are still in the groups of the
/// file they came from (`Foreign::version`, not `$ACADVER`, which SAVEAS changes), and the bridge
/// reads them as that version.
///
/// A drawing with field texts and no kept version (a new one, or one from a DXF without
/// `$ACADVER`) or a kept version older than AutoCAD 2010 gets FIELD objects in the groups of
/// AutoCAD 2010 ([`dxf_field::OBJECT_VERSION`]), and the bridge reads the drawing as that: read as
/// R2000, acadrust drops a FIELD's flags, cached value and format (#551). The bridge's text is
/// ASCII with `\U+XXXX` escapes, which this acadrust decodes for every version; a newer one that
/// does not (acadrust#213, CADCraft #2851) would leave the escapes in non-ASCII field text.
fn write_dwg(d: &Drawing, version: Version) -> Result<(Vec<u8>, craft_dwg::Unwritten)> {
    let (bridge, omitted) = dxf_write::dwg_bridge(d, version);
    // Field objects are written in the groups of AutoCAD 2010, so a drawing that has them is read
    // as at least that. Kept groups from a newer file stay as that version; older ones are read
    // as AutoCAD 2010 only when fields are written, which the other kept objects read the same.
    let fields = version >= Version::R2004 && dxf_field::writes_fields(d);
    let kept = match d.foreign.version.as_deref() {
        Some(v) if !fields || Version::for_acadver(v).is_some_and(|k| k >= Version::R2010) => Some(v),
        _ => fields.then_some(dxf_field::OBJECT_VERSION),
    };
    let (bytes, mut unwritten) = craft_dwg::encode_kept_noted(bridge.as_bytes(), version.code(), kept).map_err(dwg_error)?;
    for (kind, omitted) in omitted {
        let count = unwritten.entry(kind).or_default();
        *count = count.saturating_add(omitted);
    }
    Ok((bytes, unwritten))
}

/// Like [`write`], but image formats (PNG, JPEG, SVG, PDF) show `window` (a model-space rectangle in
/// drawing units, centred and scaled to fit the image without distortion) instead of the
/// extents. Formats that are not images (DXF, DWG) ignore the window. The window is checked with
/// [`check_window`].
pub fn write_framed(d: &Drawing, name: impl AsRef<Path>, window: Option<Bounds2>) -> Result<Vec<u8>> {
    write_framed_noted(d, name, window).map(|(bytes, _)| bytes)
}

/// [`write_framed`], also returning notes: what an image (PNG, JPEG, SVG, PDF) draws short of the
/// drawing because of a render limit, such as the dashed runs drawn continuous
/// ([`undashed_note`]), and SVGs with no geometry despite a populated model. DXF and DWG have no
/// image notes.
pub fn write_framed_noted(d: &Drawing, name: impl AsRef<Path>, window: Option<Bounds2>) -> Result<(Vec<u8>, Vec<String>)> {
    write_framed_noted_with_background(d, name, window, svg::SvgBackground::White)
}

/// Like [`write_framed_noted`], with the page background of an SVG output (`white` by default;
/// `transparent` omits the full-page white rectangle). Other formats ignore it.
pub fn write_framed_noted_with_background(
    d: &Drawing,
    name: impl AsRef<Path>,
    window: Option<Bounds2>,
    background: svg::SvgBackground,
) -> Result<(Vec<u8>, Vec<String>)> {
    write_framed_noted_with_svg(d, name, window, svg::SvgOptions { background, true_size: None })
}

/// Like [`write_framed_noted`], with the options of an SVG output. Other formats ignore them.
pub fn write_framed_noted_with_svg(
    d: &Drawing,
    name: impl AsRef<Path>,
    window: Option<Bounds2>,
    options: svg::SvgOptions,
) -> Result<(Vec<u8>, Vec<String>)> {
    let name = name.as_ref();
    // A drawing template (.dwt) is DWG content.
    let format = Format::from_path(name);
    if format == Some(Format::Dwt) {
        let mut dwg = name.as_os_str().to_owned();
        dwg.push(".dwg");
        return write_framed_noted_with_svg(d, PathBuf::from(dwg), None, options);
    }
    if let Some(w) = &window
        && is_image(name)
    {
        check_window(w)?;
    }
    let mut notes = Vec::new();
    let (bytes, undashed) = match format {
        Some(Format::Dxf | Format::Dwg) => (write_with(d, name, &SaveOptions::default())?, 0),
        Some(Format::Svg) => {
            let output = match options.true_size {
                Some(mm) => svg::render_true_size(d, &Space::Model, window, true, options.background, mm)?,
                None => svg::render(d, &Space::Model, window, true, options.background),
            };
            if !d.model.is_empty() && !output.has_geometry {
                notes.push("SVG contains no drawing geometry. Check for hidden or unsupported entities in model space.".to_owned());
            }
            (output.svg.into_bytes(), output.undashed)
        }
        Some(Format::Png) => png_framed_noted(d, &Space::Model, 2400, 1600, window)?,
        Some(Format::Jpg) => framed_noted(d, &Space::Model, (2400, 1600), window, cadcraft_render::raster::render_jpeg_over)?,
        // An export is not a plot of the Model tab: it stays in plan, as the SVG and PNG
        // exports do, whatever twist the saved `*Active` tile holds.
        Some(Format::Pdf) => {
            let o = PdfOptions { compress: true, window, model_view: Some((0.0, cadcraft_geom::Vec2::ZERO)), ..PdfOptions::default() };
            pdf::pdf_noted(d, &Space::Model, &o)?
        }
        Some(Format::Ifc) => (d.to_ifc(&name.to_string_lossy()).map(String::into_bytes).map_err(|e| IoError::Format(e.to_string()))?, 0),
        Some(Format::GbXml) => (d.to_gbxml(&name.to_string_lossy()).map(|g| g.xml.into_bytes()).map_err(|e| IoError::Format(e.to_string()))?, 0),
        _ => return Err(IoError::Unsupported(ext(name))),
    };
    notes.extend(undashed_note(undashed));
    Ok((bytes, notes))
}

/// [`write_framed_noted_with_background`], without the notes.
pub fn write_framed_with_background(d: &Drawing, name: impl AsRef<Path>, window: Option<Bounds2>, background: svg::SvgBackground) -> Result<Vec<u8>> {
    write_framed_noted_with_background(d, name, window, background).map(|(bytes, _)| bytes)
}

/// The note for `n` dashed runs an output drew continuous because of a dash limit
/// ([`cadcraft_render::DisplayList::undashed`]), or `None` when there are none.
pub fn undashed_note(n: usize) -> Option<String> {
    let runs = if n == 1 { "run" } else { "runs" };
    (n > 0).then(|| {
        format!(
            "{n} dashed {runs} (each a line, a curve or a polyline segment) drawn continuous: past the dash limit of {} pattern elements per run or {} per drawing",
            cadcraft_render::MAX_RUN_DASH_ELEMENTS,
            cadcraft_render::MAX_DASH_ELEMENTS
        )
    })
}

/// Whether `name` is written as an image (PNG, JPEG, SVG, PDF), i.e. whether framing applies to it.
pub fn is_image(name: impl AsRef<Path>) -> bool {
    Format::from_path(name).is_some_and(Format::is_image)
}

/// Largest coordinate magnitude accepted in an export window.
pub const MAX_WINDOW_COORD: f64 = 1.0e12;

/// Validate an export window: finite corners within ±[`MAX_WINDOW_COORD`], and a width and height
/// that are positive and not vanishingly small next to the coordinates (at least 1e-9 of the
/// largest coordinate magnitude, and at least 1e-9 drawing units).
pub fn check_window(w: &Bounds2) -> Result<()> {
    let coords = [w.min.x, w.min.y, w.max.x, w.max.y];
    if coords.iter().any(|c| !c.is_finite()) {
        return Err(IoError::Format("export window: coordinates must be finite numbers".into()));
    }
    let mag = coords.iter().fold(0.0_f64, |m, c| m.max(c.abs()));
    if mag > MAX_WINDOW_COORD {
        return Err(IoError::Format(format!("export window: coordinates must lie within ±{MAX_WINDOW_COORD:e}")));
    }
    let min_side = mag.max(1.0) * 1e-9;
    let (width, height) = (w.max.x - w.min.x, w.max.y - w.min.y);
    if !(width >= min_side && height >= min_side) {
        return Err(IoError::Format(format!("export window: width and height must be positive (got {width} x {height})")));
    }
    Ok(())
}

/// Render a space to PNG, fitted to its extents.
pub fn png(d: &Drawing, space: &Space, width: u32, height: u32) -> Result<Vec<u8>> {
    png_framed(d, space, width, height, None)
}

/// Render a space to PNG showing `window` (centred, fitted without margin), or fitted to its
/// extents (5% margin) when `window` is `None`. Objects are drawn with their transparency, as on
/// screen.
pub fn png_framed(d: &Drawing, space: &Space, width: u32, height: u32, window: Option<Bounds2>) -> Result<Vec<u8>> {
    png_framed_noted(d, space, width, height, window).map(|(png, _)| png)
}

/// [`png_framed`], also returning the dashed runs it drew continuous because of a dash limit
/// ([`cadcraft_render::DisplayList::undashed`]).
pub fn png_framed_noted(d: &Drawing, space: &Space, width: u32, height: u32, window: Option<Bounds2>) -> Result<(Vec<u8>, usize)> {
    framed_noted(d, space, (width, height), window, cadcraft_render::raster::render_png_over)
}

type Encode = fn(
    &cadcraft_render::DisplayList,
    &cadcraft_render::raster::View,
    &cadcraft_render::raster::RasterOptions,
    &[cadcraft_render::raster::Underlay<'_>],
) -> Option<Vec<u8>>;

/// [`png_framed_noted`] in the raster format `encode` writes.
fn framed_noted(d: &Drawing, space: &Space, (width, height): (u32, u32), window: Option<Bounds2>, encode: Encode) -> Result<(Vec<u8>, usize)> {
    let list = cadcraft_render::build(d, space, &cadcraft_render::Options { transparency: true, ..cadcraft_render::Options::default() });
    let view = png_view(&underlay_plot::plotted_bounds(&list), width, height, window);
    let ro = cadcraft_render::raster::RasterOptions::default();
    // PDF underlays' pages at the image's resolution, shown as on screen.
    let images = underlay_plot::images(d, &list, None, view.scale, Some(ro.background));
    let under: Vec<cadcraft_render::raster::Underlay> = images
        .iter()
        .map(|im| cadcraft_render::raster::Underlay {
            at: im.at,
            clip: &im.clip,
            origin: im.origin,
            u: im.u,
            v: im.v,
            width: im.width,
            height: im.height,
            rgb: &im.rgb,
            alpha: &im.alpha,
        })
        .collect();
    let image = encode(&list, &view, &ro, &under).ok_or_else(|| IoError::Format("render failed".into()))?;
    Ok((image, list.undashed))
}

/// The raster view a PNG export uses.
pub fn png_view(extents: &Bounds2, width: u32, height: u32, window: Option<Bounds2>) -> cadcraft_render::raster::View {
    match window {
        Some(w) => cadcraft_render::raster::View::fit(&w, width, height, 0.0),
        None => cadcraft_render::raster::View::fit(extents, width, height, 0.05),
    }
}

pub fn read_dxf(bytes: &[u8]) -> Result<Drawing> {
    dxf_read::read(bytes)
}
/// The drawing as R2000 ASCII DXF, whatever its own version ([`write_with`] chooses one).
pub fn write_dxf(d: &Drawing) -> String {
    dxf_write::write(d)
}

/// Regions, written as closed polylines.
mod dxf_region;

#[cfg(test)]
mod tests;
