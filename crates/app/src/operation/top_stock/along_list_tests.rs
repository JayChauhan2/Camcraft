//! #7370: the table of the settings whose levels read along the plan: each
//! listed value, and for each setting a value that is not listed.

use super::*;
use crate::links::Compensation;
use crate::machining2d::{ContourFinish, CornerRelief, CornerReliefKind, RestParams, RestSource};
use crate::operation::{ChainOverride, OpType, Tilt, seed_params};

fn seed(kind: OpType, chosen: Entry3D) -> OpParams {
    let mut p = seed_params(kind.ordinal());
    if let OpParams::Contour { entry, .. } | OpParams::Offset2D { entry, .. } | OpParams::Adaptive2D { entry, .. } | OpParams::Circular { entry, .. } = &mut p {
        *entry = chosen;
    }
    p
}

fn links_of(p: &mut OpParams) -> &mut Links {
    match p {
        OpParams::Contour { links, .. } | OpParams::Offset2D { links, .. } | OpParams::Adaptive2D { links, .. } | OpParams::Circular { links, .. } => links,
        _ => panic!("a kind with links"),
    }
}

/// A named change of one setting.
type Row = (&'static str, fn(&mut OpParams));

/// Each row changes one setting of `base`: `listed` keeps the read along the
/// plan, `refused` gives the read over the box.
fn check(base: &OpParams, listed: &[Row], refused: &[Row]) {
    assert!(reads_along(base), "the base is listed: {base:?}");
    assert!(crate::operation::stamp_7370::applies(base), "a listed setting has the salt");
    for (rows, want) in [(listed, true), (refused, false)] {
        for (name, set) in rows {
            let mut p = base.clone();
            set(&mut p);
            assert_ne!(&p, base, "{name}: the row changes a setting");
            assert_eq!(reads_along(&p), want, "{name}: {p:?}");
        }
    }
}

macro_rules! set {
    ($kind:ident, $field:ident, $value:expr) => {
        (stringify!($field = $value), |p| {
            if let OpParams::$kind { $field, .. } = p {
                *$field = $value;
            }
        })
    };
}
macro_rules! link {
    ($($field:ident).+, $value:expr) => {
        (stringify!($($field).+ = $value), |p| links_of(p).$($field).+ = $value)
    };
}

const TILT: Option<Tilt> = Some(Tilt { basis_version: 1, a_deg: 0.0, b_deg: 10.0, origin: [0.0; 3] });

#[test]
fn the_contour_settings_that_read_along_the_plan() {
    for entry in [Entry3D::Ramp, Entry3D::Helix] {
        check(&seed(OpType::Contour, entry), &[
            link!(level, Link::KeepDown), link!(level, Link::Clearance), link!(level, Link::Retract),
            link!(transition, Some(Entry3D::Plunge)), link!(transition, Some(Entry3D::Ramp)), link!(transition, Some(Entry3D::Helix)),
            link!(ramp_angle, 10.0),
            link!(approach.equal_steps, true), link!(approach.overlap, 3.0), link!(approach.ext_in, 2.0),
            link!(approach.lead_out, Some(Lead::Arc { radius: 4.0 })),
            set!(Contour, side, Side::Outside),
            set!(Contour, lead, Lead::None), set!(Contour, lead, Lead::Perpendicular { length: 3.0 }),
            set!(Contour, climb, false), set!(Contour, helix_radius, 2.5), set!(Contour, stock_to_leave, 1.0), set!(Contour, tolerance, 0.005),
        ], &[
            set!(Contour, entry, Entry3D::Plunge), set!(Contour, entry, Entry3D::Arc),
            link!(transition, Some(Entry3D::Arc)), link!(helix_pitch, 1.0), link!(pass, Link::KeepDown), link!(max_stay_down, 5.0),
            link!(approach.compensation, Compensation::Control), link!(approach.lead_height, 1.0), link!(approach.ext_out, 2.0),
            link!(approach.arc_radius, 2.0), link!(approach.predrilled, true),
            set!(Contour, side, Side::Inside), set!(Contour, tolerance, 0.05),
            set!(Contour, lead, Lead::Arc { radius: 2.0 }), set!(Contour, lead, Lead::Tangential { radius: 2.0 }),
            set!(Contour, floor_stock, 0.5), set!(Contour, tab_count, 3), set!(Contour, blend_turns, true), set!(Contour, tilt, TILT),
            set!(Contour, finish_feed, Some(100.0)),
            ("a finish pass", |p| if let OpParams::Contour { finish, .. } = p { *finish = Some(ContourFinish::DEFAULT) }),
            ("a chain row", |p| if let OpParams::Contour { chain_overrides, .. } = p { chain_overrides.push(chain_row()) }),
            ("a picked start", |p| if let OpParams::Contour { picks, .. } = p { picks.start.push(pick()) }),
        ]);
    }
}

fn pick() -> crate::path_picks::PathPick {
    crate::path_picks::PathPick::xy(crate::geo2d::Point2::new(0.0, 33.0))
}

fn chain_row() -> ChainOverride {
    ChainOverride { entity: "part".into(), chain: crate::geometry::sketch_chains::ChainId(1), side: None, reverse: true }
}

fn relief() -> CornerRelief {
    CornerRelief { kind: CornerReliefKind::Dogbone, ..Default::default() }
}

fn rest_params() -> RestParams {
    RestParams { source: RestSource::default(), previous_tool_diameter: 12.0, previous_corner_radius: 0.0, previous_stock_to_leave: 0.0, allowance: 0.0 }
}

/// The rows that 2D Offset, 2D Adaptive and Circular share.
const LADDER: &[Row] = &[
    link!(level, Link::KeepDown), link!(level, Link::Retract), link!(pass, Link::KeepDown), link!(pass, Link::Clearance),
    link!(transition, Some(Entry3D::Plunge)), link!(transition, Some(Entry3D::Ramp)), link!(transition, Some(Entry3D::Helix)),
];
const LADDER_REFUSED: &[Row] = &[
    link!(level, Link::Auto), link!(pass, Link::Auto), link!(transition, Some(Entry3D::Arc)), link!(helix_pitch, 1.0),
    link!(max_stay_down, 5.0), link!(approach.equal_steps, true), link!(approach.predrilled, true),
];

#[test]
fn the_offset_adaptive_and_circular_settings_that_read_along_the_plan() {
    for entry in [Entry3D::Ramp, Entry3D::Helix] {
        let base = seed(OpType::Offset2D, entry);
        check(&base, LADDER, LADDER_REFUSED);
        check(&base, &[set!(Offset2D, blend_turns, true)], &[
            set!(Offset2D, entry, Entry3D::Plunge), set!(Offset2D, entry, Entry3D::Arc), set!(Offset2D, blend_radius, Some(1.0)), set!(Offset2D, corner_relief, relief()),
            set!(Offset2D, tilt, TILT), set!(Offset2D, pass_start, PassStart::Outside),
            ("a picked start", |p| if let OpParams::Offset2D { picks, .. } = p { picks.start.push(pick()) }),
        ]);
        let base = seed(OpType::Circular, entry);
        check(&base, LADDER, LADDER_REFUSED);
        check(&base, &[], &[
            set!(Circular, entry, Entry3D::Plunge), set!(Circular, entry, Entry3D::Arc), set!(Circular, vault, true),
            set!(Circular, tilt, TILT), set!(Circular, pass_start, PassStart::Inside),
            ("a picked start", |p| if let OpParams::Circular { picks, .. } = p { picks.start.push(pick()) }),
        ]);
    }
    let base = seed(OpType::Adaptive2D, Entry3D::Helix);
    check(&base, LADDER, LADDER_REFUSED);
    check(&base, &[set!(Adaptive2D, blend_turns, true)], &[
        set!(Adaptive2D, entry, Entry3D::Plunge), set!(Adaptive2D, entry, Entry3D::Arc), set!(Adaptive2D, entry, Entry3D::Ramp),
        set!(Adaptive2D, method, AdaptiveMethod::Trochoidal), set!(Adaptive2D, blend_radius, Some(1.0)), set!(Adaptive2D, corner_relief, relief()),
        set!(Adaptive2D, rest, Some(rest_params())), set!(Adaptive2D, tilt, TILT), set!(Adaptive2D, pass_start, PassStart::Outside),
        ("a picked start", |p| if let OpParams::Adaptive2D { picks, .. } = p { picks.start.push(pick()) }),
    ]);
}
