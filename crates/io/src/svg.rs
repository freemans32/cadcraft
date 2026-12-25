//! SVG export of a space (vector, for the web and documents).

use cadcraft_color::Rgb;
use cadcraft_doc::{Drawing, Space};
use cadcraft_geom::{Bounds2, Vec2};
use cadcraft_render::Kind;

/// The background of an SVG export.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SvgBackground {
    /// A white page rectangle behind the drawing, as before.
    #[default]
    White,
    /// No page background: the SVG is transparent wherever nothing is drawn.
    Transparent,
}

impl SvgBackground {
    /// Parse `white` or `transparent` (case-insensitive).
    pub fn parse(s: &str) -> Option<Self> {
        if s.eq_ignore_ascii_case("white") {
            Some(Self::White)
        } else if s.eq_ignore_ascii_case("transparent") {
            Some(Self::Transparent)
        } else {
            None
        }
    }

    /// The option name (`white` or `transparent`).
    pub fn as_str(self) -> &'static str {
        match self {
            Self::White => "white",
            Self::Transparent => "transparent",
        }
    }
}

/// Export with a white background (colour 7 prints black), fitted to the extents.
pub fn export(d: &Drawing, space: &Space) -> String {
    export_window(d, space, None)
}

/// [`export`] with `background`.
pub fn export_with_background(d: &Drawing, space: &Space, background: SvgBackground) -> String {
    export_window_with_background(d, space, None, background)
}

/// Export showing exactly `window` (the `viewBox`; geometry outside it is clipped by the viewer),
/// or the extents with a 2% margin when `window` is `None`. Objects are drawn with their
/// transparency, as on screen.
pub fn export_window(d: &Drawing, space: &Space, window: Option<Bounds2>) -> String {
    export_window_with(d, space, window, true)
}

/// [`export_window`] with `background`.
pub fn export_window_with_background(d: &Drawing, space: &Space, window: Option<Bounds2>, background: SvgBackground) -> String {
    export_noted_with(d, space, window, true, background).0
}

/// [`export_window`], also returning the dashed runs it drew continuous because of a dash limit
/// ([`cadcraft_render::DisplayList::undashed`]).
pub fn export_window_noted(d: &Drawing, space: &Space, window: Option<Bounds2>) -> (String, usize) {
    export_noted(d, space, window, true)
}

/// [`export_window`], drawing transparency only when `transparency` is on.
pub fn export_window_with(d: &Drawing, space: &Space, window: Option<Bounds2>, transparency: bool) -> String {
    export_noted(d, space, window, transparency).0
}

/// [`export_window_with`] and the list's [`cadcraft_render::DisplayList::undashed`].
pub(crate) fn export_noted(d: &Drawing, space: &Space, window: Option<Bounds2>, transparency: bool) -> (String, usize) {
    export_noted_with(d, space, window, transparency, SvgBackground::White)
}

/// [`export_noted`] with `background`.
pub fn export_noted_with(d: &Drawing, space: &Space, window: Option<Bounds2>, transparency: bool, background: SvgBackground) -> (String, usize) {
    let output = render(d, space, window, transparency, background);
    (output.svg, output.undashed)
}

pub(super) struct Output {
    pub svg: String,
    pub undashed: usize,
    pub has_geometry: bool,
}

pub(super) fn render(d: &Drawing, space: &Space, window: Option<Bounds2>, transparency: bool, background: SvgBackground) -> Output {
    let list = cadcraft_render::build(d, space, &cadcraft_render::Options { transparency, ..cadcraft_render::Options::default() });
    let b = window.filter(|w| !w.is_empty()).unwrap_or_else(|| crate::underlay_plot::plotted_bounds(&list));
    let px_per_unit = 3200.0 / b.width().max(b.height()).max(1e-9);
    let images = crate::underlay_plot::images(d, &list, None, px_per_unit, None);
    render_list(&list, window, None, background, None, &images)
}

/// Opacity for a transparent primitive, a transparent wipeout's mask included (none for an
/// opaque one).
/// The part of the line (a ray from `base`, or both ways) through `base` along `dir` that lies in
/// the box `lo`..`hi`, as its two ends, or `None` when it has no finite part there. Every sum is
/// of a point in the box and a distance inside it, so none overflows when the box is finite.
fn clip_infinite(base: Vec2, dir: Vec2, lo: Vec2, hi: Vec2, ray: bool) -> Option<(Vec2, Vec2)> {
    let (mut t0, mut t1) = (if ray { 0.0 } else { f64::NEG_INFINITY }, f64::INFINITY);
    for (p, d, l, h) in [(base.x, dir.x, lo.x, hi.x), (base.y, dir.y, lo.y, hi.y)] {
        if d == 0.0 {
            if !(l..=h).contains(&p) {
                return None;
            }
        } else {
            let (a, b) = ((l - p) / d, (h - p) / d);
            t0 = t0.max(a.min(b));
            t1 = t1.min(a.max(b));
        }
    }
    if !(t0 <= t1 && t0.is_finite() && t1.is_finite()) {
        return None;
    }
    let (a, e) = (base + dir * t0, base + dir * t1);
    (a.is_finite() && e.is_finite()).then_some((a, e))
}

fn opacity(p: &cadcraft_render::DPrim) -> Option<String> {
    (p.transparency != 0).then(|| format!("{:.2}", f64::from(p.alpha()) / 255.0))
}

/// Write a display list (as [`export_window`] does for a space's own) on a white background.
pub fn export_list(list: &cadcraft_render::DisplayList, window: Option<Bounds2>) -> String {
    export_list_with(list, window, None, SvgBackground::White)
}

/// [`export_list`] with `background`; without a page background (transparent), no full-page white
/// rectangle is written, so empty areas stay transparent and the drawing shows through.
pub fn export_list_with_background(list: &cadcraft_render::DisplayList, window: Option<Bounds2>, background: SvgBackground) -> String {
    export_list_with(list, window, None, background)
}

/// [`export_list_with_background`] clipping the drawing to `polygon`, if given.
pub fn export_list_with(
    list: &cadcraft_render::DisplayList,
    window: Option<Bounds2>,
    polygon: Option<&[cadcraft_geom::Vec2]>,
    background: SvgBackground,
) -> String {
    render_list(list, window, polygon, background, None, &[]).svg
}

/// Write a plot. Pass millimetres per display-list unit when plotting with lineweights,
/// or `None` to use the legacy SVG hairline for all strokes. `images`: PDF underlays' pages, each
/// drawn before the primitive it comes before.
pub(crate) fn export_plot_list(
    list: &cadcraft_render::DisplayList,
    window: Option<Bounds2>,
    polygon: Option<&[cadcraft_geom::Vec2]>,
    background: SvgBackground,
    mm_per_unit: Option<f64>,
    images: &[crate::underlay_plot::PlotImage],
) -> String {
    render_list(list, window, polygon, background, mm_per_unit, images).svg
}

fn render_list(
    list: &cadcraft_render::DisplayList,
    window: Option<Bounds2>,
    polygon: Option<&[cadcraft_geom::Vec2]>,
    background: SvgBackground,
    mm_per_unit: Option<f64>,
    images: &[crate::underlay_plot::PlotImage],
) -> Output {
    let window = window.filter(|w| !w.is_empty());
    let b = window.unwrap_or_else(|| crate::underlay_plot::plotted_bounds(list));
    // A single point (or a zero-size window) has no extent: show a unit box centred on it.
    let point = !b.is_empty() && b.width().max(b.height()) <= 1e-9;
    let (w, h) = if b.is_empty() {
        (1.0, 1.0)
    } else if point {
        (0.0, 0.0)
    } else {
        (b.width().max(1e-9), b.height().max(1e-9))
    };
    let m = if point {
        0.5
    } else if window.is_some() {
        0.0
    } else {
        (w.max(h)) * 0.02
    };
    let (x0, y1) = if b.is_empty() { (0.0, 1.0) } else { (b.min.x - m, b.max.y + m) };
    let vw = w + 2.0 * m;
    let vh = h + 2.0 * m;
    let stroke = vw.max(vh) / 1500.0;
    // Decimals: at least 6, more when the stroke would otherwise lose its leading digits.
    let dp = (3.0 - stroke.log10().floor()).clamp(6.0, 15.0) as usize;
    use craft_svg::write::{SvgWriter, num};
    let mut writer = SvgWriter::fragment();
    writer
        .root()
        .attr("viewBox", format!("0 0 {} {}", num(vw, dp), num(vh, dp)))
        .attr("width", format!("{:.0}", 1600.0))
        .attr("height", format!("{:.0}", 1600.0 * (vh / vw)))
        .open();
    if background == SvgBackground::White {
        writer.tag("rect").attr("width", "100%").attr("height", "100%").attr("fill", "white").empty();
    }
    let white = Rgb(255, 255, 255);
    let tx = |x: f64| x - x0;
    let ty = |y: f64| y1 - y;
    let mut images: Vec<&crate::underlay_plot::PlotImage> = images.iter().collect();
    images.sort_by_key(|im| im.at);
    let mut images = images.into_iter().enumerate().peekable();
    let image = |n: usize, im: &crate::underlay_plot::PlotImage| -> String {
        use std::fmt::Write as _;
        let mut s = String::new();
        let Some(png) = cadcraft_render::raster::pixels_png(im.width, im.height, &im.rgb, &im.alpha) else { return s };
        // The unit square (its top row at y = 0) onto the page's parallelogram, in SVG units.
        let top = im.origin + im.v;
        let m = [im.u.x, -im.u.y, -im.v.x, im.v.y, tx(top.x), ty(top.y)];
        if m.iter().any(|v| !v.is_finite()) {
            return s;
        }
        // Seen through a viewport: clipped to it.
        let clipped = !im.clip.is_empty();
        if clipped {
            let _ = write!(s, r#"<clipPath id="cc-underlay-{n}"><path d=""#);
            for t in im.clip.chunks(3) {
                if let [a, b2, cc] = t {
                    let _ = write!(s, "M{:.dp$} {:.dp$}L{:.dp$} {:.dp$}L{:.dp$} {:.dp$}Z", tx(a.x), ty(a.y), tx(b2.x), ty(b2.y), tx(cc.x), ty(cc.y));
                }
            }
            let _ = write!(s, r#""/></clipPath><g clip-path="url(#cc-underlay-{n})">"#);
        }
        let _ = write!(
            s,
            r#"<image width="1" height="1" preserveAspectRatio="none" transform="matrix({:.dp$} {:.dp$} {:.dp$} {:.dp$} {:.dp$} {:.dp$})" href="data:image/png;base64,{}"/>"#,
            m[0],
            m[1],
            m[2],
            m[3],
            m[4],
            m[5],
            base64(&png)
        );
        if clipped {
            s.push_str("</g>");
        }
        s
    };
    let clipped = polygon.is_some();
    if let Some(poly) = polygon {
        let points = craft_svg::drawing_write::points(poly.iter().map(|q| [tx(q.x), ty(q.y)]), dp);
        writer.tag("clipPath").attr("id", "twist-window").open();
        writer.tag("polygon").attr("points", points).empty();
        writer.close();
        writer.tag("g").attr("clip-path", "url(#twist-window)").open();
    }
    // Count only what the primitive loop writes. The page and clip are not drawing
    // geometry, and some primitives (such as images) write no SVG element. A wipeout's
    // white mask alone leaves the page looking blank, so masks don't count either.
    let mut geometry_bytes = 0;
    for (i, p) in list.prims.iter().enumerate() {
        while let Some((n, im)) = images.next_if(|(_, im)| im.at <= i) {
            let before = writer.len();
            writer.raw(&image(n, im));
            geometry_bytes += writer.len() - before;
        }
        let before = writer.len();
        let c = p.display_rgb(white).hex();
        let op = opacity(p);
        let pts = list.points(p);
        let stroke_width = || {
            // SVG cannot draw a zero-width stroke. Use a thin paper width for 0.00 mm
            // when lineweights are enabled, independent of the viewBox or paper size.
            const ZERO_LINEWEIGHT_MM: f64 = 0.01;
            let paper_width = if p.lw == 0.0 { ZERO_LINEWEIGHT_MM } else { f64::from(p.lw) };
            let width = mm_per_unit.filter(|mm| *mm > 0.0 && mm.is_finite()).map(|mm| paper_width / mm).filter(|w| *w > 0.0 && w.is_finite());
            let Some(width) = width else { return num(stroke, dp).to_string() };
            // Widths in plot units can be much smaller than the legacy hairline.
            // Give them enough digits of their own, using SVG's exponent notation
            // when fixed decimals would need more than the writer's precision cap.
            let places = 6.0 - width.log10().floor();
            if places > 15.0 { format!("{width:.6e}") } else { num(width, dp.max(places as usize)).to_string() }
        };
        match p.kind {
            Kind::Polyline => {
                let points = craft_svg::drawing_write::points(pts.iter().map(|q| [tx(q.x), ty(q.y)]), dp);
                let mut tag = writer.tag("polyline").attr("fill", "none").attr("stroke", &c);
                if let Some(op) = &op {
                    tag = tag.attr("opacity", op);
                }
                tag.attr("stroke-width", stroke_width())
                    .attr("stroke-linecap", "round")
                    .attr("stroke-linejoin", "round")
                    .attr("points", points)
                    .empty();
            }
            Kind::Tris | Kind::Mask => {
                let c = if p.kind == Kind::Mask { white.hex() } else { c };
                let triangles = pts
                    .chunks(3)
                    .filter_map(|t| if let [a, b, c] = t { Some([[tx(a.x), ty(a.y)], [tx(b.x), ty(b.y)], [tx(c.x), ty(c.y)]]) } else { None });
                let path = craft_svg::drawing_write::triangles(triangles, dp);
                let mut tag = writer.tag("path").attr("fill", &c);
                if let Some(op) = &op {
                    tag = tag.attr("opacity", op);
                }
                tag.attr("d", path).empty();
            }
            Kind::Image { .. } => {}
            Kind::Point => {
                if let Some(q) = pts.first() {
                    let mut tag =
                        writer.tag("circle").attr("cx", num(tx(q.x), dp)).attr("cy", num(ty(q.y), dp)).attr("r", num(stroke, dp)).attr("fill", &c);
                    if let Some(op) = &op {
                        tag = tag.attr("opacity", op);
                    }
                    tag.empty();
                }
            }
            Kind::Infinite { ray } => {
                if let (Some(bp), Some(dir)) = (pts.first(), pts.get(1)) {
                    // Cut the line to the picture, plus room for its stroke, in picture coordinates:
                    // nothing is added to a far coordinate, so no sum can overflow (the writer
                    // would write an infinity as 0), however large the picture is.
                    let paper_width = if p.lw == 0.0 { 0.01 } else { f64::from(p.lw) };
                    let width =
                        mm_per_unit.filter(|mm| *mm > 0.0 && mm.is_finite()).map(|mm| paper_width / mm).filter(|w| w.is_finite()).unwrap_or(stroke);
                    let margin = (vw.max(vh) * 0.05).max(2.0 * width).min(f64::MAX / 4.0);
                    let base = Vec2::new(tx(bp.x), ty(bp.y));
                    let (lo, hi) = (Vec2::new(-margin, -margin), Vec2::new((vw + margin).min(f64::MAX), (vh + margin).min(f64::MAX)));
                    // A line with no finite part in the picture is not drawn.
                    let Some((a, e)) = clip_infinite(base, Vec2::new(dir.x, -dir.y), lo, hi, ray) else { continue };
                    let mut tag = writer
                        .tag("line")
                        .attr("x1", num(a.x, dp))
                        .attr("y1", num(a.y, dp))
                        .attr("x2", num(e.x, dp))
                        .attr("y2", num(e.y, dp))
                        .attr("stroke", &c);
                    if let Some(op) = &op {
                        tag = tag.attr("opacity", op);
                    }
                    tag.attr("stroke-width", stroke_width()).empty();
                }
            }
        }
        if p.kind != Kind::Mask {
            geometry_bytes += writer.len() - before;
        }
    }
    // Pages drawn after the last primitive.
    for (n, im) in images {
        let before = writer.len();
        writer.raw(&image(n, im));
        geometry_bytes += writer.len() - before;
    }
    let has_geometry = geometry_bytes > 0;
    if clipped {
        writer.close();
    }
    writer.close();
    Output { svg: writer.finish(), undashed: list.undashed, has_geometry }
}

/// `bytes` in base64 (RFC 4648, with padding), for a data URL.
fn base64(bytes: &[u8]) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let sym = |i: u32| char::from(ABC.get((i & 63) as usize).copied().unwrap_or(b'A'));
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = |k: usize| u32::from(chunk.get(k).copied().unwrap_or(0));
        let n = (b(0) << 16) | (b(1) << 8) | b(2);
        out.push(sym(n >> 18));
        out.push(sym(n >> 12));
        out.push(if chunk.len() > 1 { sym(n >> 6) } else { '=' });
        out.push(if chunk.len() > 2 { sym(n) } else { '=' });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use cadcraft_doc::{Common, Drawing, EntityKind, Line, Space};
    use cadcraft_geom::{Vec2, Vec3};

    const PAGE_RECT: &str = r#"width="100%" height="100%" fill="white""#;

    fn drawing() -> Drawing {
        let mut d = Drawing::new_metric();
        let line = EntityKind::Line(Line { a: Vec3::ZERO, b: Vec3::new(10.0, 5.0, 0.0) });
        d.add(&Space::Model, Common::default(), line).unwrap();
        d
    }

    #[test]
    fn the_default_svg_export_keeps_the_white_page_rectangle() {
        let svg = export(&drawing(), &Space::Model);
        assert!(svg.contains(PAGE_RECT), "{svg}");
        assert!(svg.contains("<polyline"), "the drawing is written");
    }

    #[test]
    fn a_transparent_svg_export_omits_the_white_page_rectangle() {
        let svg = export_with_background(&drawing(), &Space::Model, SvgBackground::Transparent);
        assert!(!svg.contains(PAGE_RECT), "{svg}");
        assert!(!svg.contains(r#"fill="white""#), "no white page fill in the transparent export: {svg}");
        assert!(svg.contains("<polyline"), "the drawing is still written");
    }

    #[test]
    fn a_transparent_window_export_of_an_empty_list_has_no_page_rectangle() {
        let empty = cadcraft_render::DisplayList::default();
        let white = export_list(&empty, None);
        assert!(white.contains(PAGE_RECT), "{white}");
        let clear = export_list_with_background(&empty, None, SvgBackground::Transparent);
        assert!(!clear.contains("rect"), "{clear}");
    }

    #[test]
    fn a_transparent_export_keeps_a_wipeout_mask_fill() {
        let mut d = drawing();
        let boundary = vec![Vec2::ZERO, Vec2::new(4.0, 0.0), Vec2::new(4.0, 3.0), Vec2::new(0.0, 3.0)];
        d.add(&Space::Model, Common::default(), EntityKind::Wipeout(cadcraft_doc::Wipeout { boundary })).unwrap();
        let svg = export_with_background(&d, &Space::Model, SvgBackground::Transparent);
        assert!(!svg.contains(PAGE_RECT), "the page background is omitted: {svg}");
        assert!(svg.contains(r##"<path fill="#ffffff""##), "the WIPEOUT mask still paints white: {svg}");
    }

    fn wipeout_only(frames: i64) -> Drawing {
        let mut d = Drawing::new_metric();
        let boundary = vec![Vec2::ZERO, Vec2::new(4.0, 0.0), Vec2::new(4.0, 3.0), Vec2::new(0.0, 3.0)];
        d.add(&Space::Model, Common::default(), EntityKind::Wipeout(cadcraft_doc::Wipeout { boundary })).unwrap();
        d.header.set_i64("WIPEOUTFRAME", frames);
        d
    }

    #[test]
    fn a_wipeout_mask_alone_is_not_visible_geometry() {
        let output = render(&wipeout_only(0), &Space::Model, None, true, SvgBackground::White);
        assert!(output.svg.contains(r##"<path fill="#ffffff""##), "the mask is still painted: {}", output.svg);
        assert!(!output.has_geometry, "a white mask on a white page looks blank");
    }

    #[test]
    fn a_wipeout_frame_is_visible_geometry() {
        assert!(render(&wipeout_only(1), &Space::Model, None, true, SvgBackground::White).has_geometry);
    }

    #[test]
    fn a_line_with_a_frameless_wipeout_is_visible_geometry() {
        let mut d = wipeout_only(0);
        let line = EntityKind::Line(Line { a: Vec3::ZERO, b: Vec3::new(10.0, 5.0, 0.0) });
        d.add(&Space::Model, Common::default(), line).unwrap();
        assert!(render(&d, &Space::Model, None, true, SvgBackground::White).has_geometry);
    }
}
