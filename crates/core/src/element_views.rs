//! Queries and initializers for view, annotation, and level records. No widget state is stored in the records.

use crate::geom::P2;
use crate::graphics::Graphics;
use crate::view_range::ViewRange;
use crate::model::{DetailView, Dimension, Guid, Level, Model, PlacedImage, Schedule, Section, Sheet, Spot, View3D};
use bimcraft_i18n::msg;

pub fn new_level(name: impl Into<String>, elevation: f64) -> Level {
    Level {
        name: name.into(),
        elevation,
        view_range: ViewRange::default(),
        crop: None,
        extent: None,
        graphics: Graphics::default(),
        section_box: false,
        computation_height: crate::model::CUT_HEIGHT,
        elevation_base: Default::default(),
        underlay: None,
    }
}

/// The lens it is seen through while it's in perspective; none while it's parallel.
pub fn view3d_lens(value: &View3D) -> Option<f64> {
    value.perspective.filter(|p| p.on).map(|p| p.lens)
}

/// The default 3D view, `{3D}`, as it is before anything changes it.
pub fn default_view3d() -> View3D {
    View3D {
        name: "{3D}".into(),
        azimuth: crate::view3d::AZIMUTH,
        elevation: crate::view3d::ELEVATION,
        graphics: Graphics::default(),
        section_box: None,
        perspective: None,
        camera: None,
        display: Default::default(),
        work_plane: None,
    }
}

/// A spot elevation in `view` at `at`, as a command makes one before it says more.
pub fn new_spot(view: Guid, at: P2) -> Spot {
    Spot {
        view,
        at,
        host: None,
        slope: false,
        coordinate: false,
        origin: Default::default(),
        type_name: None,
        leader: true,
        shoulder: true,
        end: None,
    }
}

/// The field a tag of category `cat` shows unless it names one: a door's, window's or bar's mark, a room's name, else the type.
pub fn usual_tag_field(cat: &str) -> &'static str {
    match cat {
        "door" | "window" | "rebar" => msg!("Mark"),
        "room" => msg!("Name"),
        _ => msg!("Type"),
    }
}

/// The middle of its region, in the parent's coordinates.
pub fn detail_middle(value: &DetailView) -> P2 {
    (value.region[0] + value.region[1]) * 0.5
}

/// What its mark says: its name, without the number the name starts with (`D-01 Corner` reads `Corner`; renamed, the new
/// name reads as it is). A view named only by its number keeps it.
pub fn detail_label(value: &DetailView) -> &str {
    let name = value.name.trim();
    let number = value.number.trim();
    if !number.is_empty()
        && let Some(rest) = name.strip_prefix(number)
    {
        let rest = rest.trim_start();
        if !rest.is_empty() {
            return rest;
        }
    }
    name
}

/// The way it looks: square to its line, to the left.
pub fn section_looking(value: &Section) -> P2 {
    (value.end - value.start).unit().perp()
}

/// Whether it's drawn with no title block at all ([`crate::titleblock::NONE`]): no border, title box or folding marks.
pub fn sheet_has_no_title_block(value: &Sheet) -> bool {
    value.title_block == crate::titleblock::NONE
}


/// Segment `i`'s text `field` (prefix, suffix, above, below or replace): its own, else the dimension's.
pub fn dimension_text<'a>(value: &'a Dimension, i: usize, field: &str) -> &'a str {
    let own =
        value.texts.iter().find(|t| t.segment == i).and_then(|t| t.fields().into_iter().find(|(n, _)| *n == field)).map(|(_, t)| t);
    let whole = match field {
        "prefix" => &value.prefix,
        "suffix" => &value.suffix,
        "above" => &value.above,
        "below" => &value.below,
        _ => &value.replace,
    };
    own.filter(|t| !t.is_empty()).unwrap_or(whole)
}

/// Its PDF page's size on paper, mm, when it is one the project holds as a drawing.
pub fn image_paper(value: &PlacedImage, m: &Model) -> Option<[f64; 2]> {
    let d = m.pdfs.get(&value.picture)?.drawing();
    Some([d.size[0] * 25.4 / 72.0, d.size[1] * 25.4 / 72.0])
}

/// How tall it stands, mm: its width over its paper's aspect when it's a PDF's page (exact, so a drawing to scale lies
/// true), else its picture's; none where the project doesn't hold its picture.
pub fn image_height(value: &PlacedImage, m: &Model) -> Option<f64> {
    let (w, h) = m.images.get(&value.picture)?.size();
    if let Some([pw, ph]) = m.pdfs.get(&value.picture).map(|d| d.drawing().size)
        && pw > 0.0
        && ph > 0.0
    {
        return Some(value.width * ph / pw);
    }
    (w > 0).then(|| value.width * h as f64 / w as f64)
}

/// Its corners, lower left and upper right, in plan.
pub fn image_bounds(value: &PlacedImage, m: &Model) -> Option<[P2; 2]> {
    let h = image_height(value, m)?;
    Some([P2(value.at.0 - value.width / 2.0, value.at.1 - h / 2.0), P2(value.at.0 + value.width / 2.0, value.at.1 + h / 2.0)])
}

/// The category it's of, as elements name theirs: `room`.
pub fn schedule_category(value: &Schedule) -> String {
    crate::commands::category(&value.of)
}
