//! The binary plot style tables of other programs. The files are written here, in the form the published ones have.

use cadcraft_color::Rgb;
use cadcraft_doc::{EndStyle, FillStyle, JoinStyle, PlotStyleTable};
use cadcraft_io::plotstyle_file::read_plot_style_table;

/// One style, the lines that differ from an object's style replaced by `own`.
fn style(i: usize, name: &str, own: &str) -> String {
    let mut lines = vec![
        ("color", "-1006632961"),
        ("mode_color", "-1006632961"),
        ("color_policy", "1"),
        ("screen", "100"),
        ("linetype", "31"),
        ("lineweight", "0"),
        ("fill_style", "73"),
        ("end_style", "4"),
        ("join_style", "5"),
    ];
    for (key, value) in own.split(' ').filter_map(|p| p.split_once('=')) {
        lines.iter_mut().filter(|l| l.0 == key).for_each(|l| l.1 = value);
    }
    let body: String = lines.iter().map(|(k, v)| format!("  {k}={v}\n")).collect();
    format!(" {i}{{\n  name=\"{name}\n  localized_name=\"{name}\n  description=\"\n{body} }}\n")
}

fn file(kind: &str, text: &str) -> Vec<u8> {
    let packed = miniz_oxide::deflate::compress_to_vec_zlib(text.as_bytes(), 6);
    let mut out = format!("PIAFILEVERSION_2.0,{kind}VER1,compress\r\npmzlibcodec").into_bytes();
    out.extend([0; 4]);
    out.extend((text.len() as u32).to_le_bytes());
    out.extend((packed.len() as u32).to_le_bytes());
    out.extend(packed);
    out
}

/// A colour-dependent table where the styles of `own` differ from the object's.
fn ctb(own: &[(usize, &str)]) -> Vec<u8> {
    let styles: String = (0..255).map(|i| style(i, &format!("Color_{}", i + 1), own.iter().find(|o| o.0 == i + 1).map_or("", |o| o.1))).collect();
    // The last width is written as some files do, followed by the same number in another writing.
    let widths = " 0=0.0\n 1=0.18\n 2=0.25\n 3=0.35000000002 (/_]L9F9FUC](H )\n";
    file(
        "CTB",
        &format!("description=\"Office\nscale_factor=1.0\napply_factor=FALSE\nplot_style{{\n{styles}}}\ncustom_lineweight_table{{\n{widths}}}\n"),
    )
}

fn read(bytes: &[u8]) -> (PlotStyleTable, Vec<String>) {
    read_plot_style_table(bytes).unwrap()
}

#[test]
fn a_colour_table_gives_the_colours_widths_and_greys_of_its_styles() {
    let (t, notes) = read(&ctb(&[
        (1, "color=-1023410176 color_policy=5 lineweight=4"),
        (2, "color=-1006665984 mode_color=-1024751852 color_policy=5 screen=60"),
        (3, "color_policy=3 linetype=1 fill_style=66 end_style=1 join_style=0"),
        (4, "color_policy=5"),
        (5, "linetype=22"),
    ]));
    assert!(t.is_color_dependent() && t.description == "Office");
    let of = |c: u8| t.by_color(c).unwrap();
    assert_eq!((of(1).color, of(1).lineweight, of(1).grayscale), (Some(Rgb(0, 0, 0)), Some(35), false));
    assert_eq!((of(2).color, of(2).screening), (Some(Rgb(0xEB, 0x87, 0x14)), 60), "the true colour, not the closest index colour");
    assert_eq!((of(3).color, of(3).grayscale, of(3).linetype.as_deref()), (None, true, Some("DASHED")));
    assert_eq!((of(3).fill, of(3).end, of(3).join), (FillStyle::Crosshatch, EndStyle::Square, JoinStyle::Miter));
    assert_eq!(of(4).color, Some(Rgb(255, 255, 255)), "white, chosen");
    assert_eq!((of(5).linetype.as_deref(), notes.len()), (None, 1), "a linetype we do not have is said: {notes:?}");
    assert_eq!(of(200), &cadcraft_doc::PlotStyle::object("Color_200"));
}

#[test]
fn a_named_table_keeps_the_names_of_its_styles() {
    let text = format!("plot_style{{\n{}{}}}\n", style(0, "Normal", ""), style(1, "Existing", "screen=40"));
    let (t, _) = read(&file("STB", &text));
    assert!(!t.is_color_dependent());
    assert_eq!((t.styles.len(), t.by_name("Existing").unwrap().screening), (2, 40));
}

#[test]
fn a_damaged_table_is_refused() {
    let good = ctb(&[(255, "screen=10")]);
    let whole = read(&good);
    for n in 0..good.len() {
        // Without the checksum at its end the text is still whole.
        assert!(read_plot_style_table(&good[..n]).map_or(true, |cut| cut == whole), "cut at {n}");
    }
    assert!(read_plot_style_table(&good[..good.len() - 40]).is_err());
    // A few bytes that unpack to more than any table holds, and blocks without end.
    assert!(read_plot_style_table(&file("CTB", &" ".repeat(cadcraft_doc::MAX_TABLE_FILE + 1))).is_err());
    assert!(read_plot_style_table(&file("STB", &"a{\n".repeat(100_000))).is_err());
    assert!(read_plot_style_table(&file("PC3", "")).is_err());
}
