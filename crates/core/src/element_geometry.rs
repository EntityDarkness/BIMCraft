//! Geometry queries on element data, independent of editing and UI state.

use crate::geom::{self, P2};
use crate::model::{Floor, Roof};

/// What of its shape lies within `reach` of `q`, as Modify Sub Elements picks it: the nearest of its shape's points and
/// its outline's and openings' corners; else both ends of the nearest edge, a split line's, the outline's or an
/// opening's; else nothing.
pub fn floor_shape_pick(value: &Floor, q: P2, reach: f64) -> Vec<P2> {
    let rings = || std::iter::once(&value.boundary).chain(&value.openings);
    let corners = value.shape.points.iter().map(|p| p.at).chain(rings().flatten().copied());
    if let Some(c) = corners.filter(|c| c.dist(q) <= reach).min_by(|a, b| a.dist(q).total_cmp(&b.dist(q))) {
        return vec![c];
    }
    let edges = value.shape.lines.iter().map(|l| (l.a, l.b)).chain(rings().flat_map(|r| geom::ring_edges(r)));
    let off = |(a, b): &(P2, P2)| geom::dist_to_segment(q, *a, *b);
    edges.filter(|e| off(e) <= reach).min_by(|x, y| off(x).total_cmp(&off(y))).map_or_else(Vec::new, |(a, b)| vec![a, b])
}

/// Why it can't take a shape: only a flat roof by footprint, joining none, has its top folded by points and split
/// lines. None when it can.
pub fn roof_unshapeable(value: &Roof) -> Option<&'static str> {
    if value.extrusion.is_some() {
        Some("an extruded roof takes its shape from its profile: only a flat roof by footprint takes points and split lines")
    } else if value.slope != 0.0 {
        Some(
            "a pitched roof's slopes come from its `slope`: only a flat roof takes points and split lines: `modify` its `slope` to 0, or `reset_shape`",
        )
    } else if value.join.is_some() {
        Some("a roof joining another ends at that one's top: only a flat roof joining none takes points and split lines")
    } else {
        None
    }
}

/// Its footprint's edges as `gables` numbers them: its boundary's, then each courtyard's.
pub fn roof_edges(value: &Roof) -> impl Iterator<Item = (P2, P2)> {
    geom::ring_edges(&value.boundary).chain(value.courtyards.iter().flat_map(|c| geom::ring_edges(c)))
}

/// The slope of each edge of its footprint, degrees, as `edges` numbers them: its own in `slopes`, else the roof's.
pub fn roof_edge_slopes(value: &Roof) -> Vec<f64> {
    (0..roof_edges(value).count()).map(|i| value.slopes.get(i).copied().filter(|s| *s > 0.0).unwrap_or(value.slope)).collect()
}
