## #7370 - The 2D level read looks along the plan, not over its box

**Decision.** `LevelStock::reread` first reads the stock at the start over the XY box of the first plan, as before. Where stock over the Top stands in that box, it reads the stock along the plan. Each move gives one capsule for each chord (`Move::chords`), grown by the tool radius and, on an XY arc, by the chord's sagitta and the radius mismatch (one function, `swept_read::chord_sweeps`, shared with the #7205 band proof). A vertical-plane arc gives one capsule that holds its whole circle. The lower of the two reads sets the levels, so a level can only go where the box held stock that the tool does not meet. The second plan is kept when its own capsules meet no stock over the laid top and over the Top.

**Why.** The box holds corners where the tool does not go. With stock at such a corner, the level at Top stayed and ran in air. With the level link Auto or Keep down that pass took the only lead-in, and the tool went down at the wall to the first cutting level. All arms that call `reread` use the new read: 2D Contour on picked chains, sketches and open boundaries, closed rings that do not take the band proof (for example a ramp entry), 2D Offset, 2D Adaptive (Spiral, no rest) and Circular (Auto pass start).

**The cells near each capsule.** `stock_sim::swept_top` tests only the grid cells near each capsule: every cell whose centre lies within one cell diagonal of it, the law of `region_top`. No polygon is built. A capsule meets each grid row in one interval, and each cell is read once. The cost follows the rows of the capsules, and not the box of the path times the corners of a polygon.

**The level link Auto keeps the box figure.** `contour_stay_default::promote` turns Auto into Keep down when the flutes reach from the stock top to the bottom. With Keep down the one lead-out runs at the bottom, and it can cut stock beside the ring that no level cut (#8250, a defect on `main`). A lower stock top would turn Auto into Keep down more often. The plan thus carries two tops (`LaidTop`): `Approach::stock_top` from the read along the path sets the levels, and `Approach::stay_down_top` from the box sets the link. Where the box of the second plan reads higher than the box of the first, the arm plans again with the raw top for the link: `main` refused that second plan and kept the raw top. The pin `a_lower_level_read_does_not_make_auto_stay_down` measures the axial engagement of each move.

**Safety.** A level is removed only when the grid of the program ahead shows no stock over the Top under any capsule of the plan. Every move counts, rapids included. An arc with no radius, a number that is not finite or a cell with no verdict gives no reading, and the box read stands. In a sweep of 3366 cases (2880 Contours on a round part, a square part and a frame, with eight cleared bands, all entries, transitions and level links, stock to leave, tabs, overlap, lead-outs and three stepdowns; 486 2D Offset, Circular and 2D Adaptive), the axial engagement of each move was measured on the height grid that the program ahead left, on `main` and on this change. 618 cases changed their levels. 970 cases have a feed over the stepdown on `main` and on this change, the same cases, and none is deeper on this change (#8250). No rapid and no plunge cuts deeper.

**Warnings.** Two of the 3366 cases have one more warning: `PlungeTooDeep`, 6.0 mm at a limit of 4 mm. The measured bite of that plunge is 4.0 mm, one stepdown. `main` already warns there: the rapid over that plunge has `RapidInStock`. Both warnings come from the sure grid of #6260, which does not credit a cell that a cut covers only in part. On `main` the plunge went only to Top, 2 mm. The warning laws did not change, and the warning stays.

**An arc to the next level keeps the box read.** A Contour whose transition (or entry, where no transition is set) is Arc goes to its next level on an arc that runs past the ring, into stock that the level over it left. After a first level that cuts, this arc is deeper than one stepdown: 4.206 mm at 4 mm with a link that stays down, 7.665 mm at 4 mm with the link Retract. `main` has the same defect after a pass at Top that cuts. `reads_along` keeps the box read for these Contours, with each level link, so this change adds no such case. Their air pass stays. With the box read the second plan has the rule of `main`: it is kept only when both boxes read the same top.

**No new dive in place of the entry.** With a lower first level the Arc entry can have no room (a ring in a hole). The tool then dives one stepdown into stock at the plunge feed (`StandInDive`), where the plan with the level at Top went in on the selected transition. Where only the read along the plan lowers the top and the second plan has more of these dives than the first, the arm keeps the first plan. The levels are those of `main`.

**The arc bound.** The band proof counts a full turn for each XY arc. A long flat arc has few chords, so that bound grew one capsule by up to the arc's diameter, and a 2D Adaptive plan with fitted arcs still read the stock at the corner. The level read takes the angle that the arc turns by. The band proof keeps its own bound: its answers do not change.

**The limits and their note.** One read takes at most 50 million grid rows over all its capsules, and it holds at most 2 million capsules (80 MB). The rows are counted before the first cell is read. A path over a limit keeps the box read, and the operation says so: `Stock at start: the path is too long to read the stock along it`. A second plan over a limit gives the same note. The whole `reread` (box read, read along the first plan, and the check of the second plan), release build, 0.5 mm cells:

| Plan | Whole reread |
|---|---|
| 3899 short feeds that do not overlap, 400 mm stock, R3 (26.3 s before) | 72 ms |
| 3899 short feeds, 200 mm stock, R3 | 27 ms |
| 1499 half-turn arcs, 200 mm stock, R3 (5.8 s before) | 0.48 s |
| 22224 short feeds, 100 mm stock, R3 | 70 ms |
| 100000 short feeds, 400 mm stock, R3 | 0.45 s |
| 100000 short feeds, 400 mm stock, R25 | 1.9 s |

**A replan that meets stock up to the Top is kept.** The old check asked for the same top in both reads. A first plan over Z30 and a second plan that also meets stock at the Top gave a refusal and the false note "reaches standing stock". Stock up to the Top is under the first level and adds no level.

**Air-pass note.** `Air pass at Top Z:` stays. It can still occur where only one move (a ramp, a link) meets standing stock and keeps the level at Top for the whole pass. Its integration pin used the box case of this issue, which now has no air pass; a unit pin of the note (`an_air_pass_that_takes_the_lead_in_is_named` in `level_stock_tests.rs`) replaces it.

**Stamp.** The scoped salt `stamp_7370` makes the caches of the Contour, 2D Offset, 2D Adaptive and Circular operations read Stale once, but only when an operation that cuts, or a carry, is ahead (`rest::prior_digest`). Without one the read does not run (`LevelStock::may_read`), so the output cannot change. A bump of `GENERATOR_OUTPUT_VERSION` would also stale every other operation, whose output does not change. The stamp pins of the legacy open-chain Contours (Inside and Outside have a cut ahead) and the stamp line of the router demo project (its 2D Contour has a Drill and a Pocket ahead) are captured again; the moves of the demo do not change.

**Considered and dropped.**
- One polygon union of all capsules, read with `region_top` (the first form of this change). It tested each cell of the box against each corner of the union. Its limit of 4000 moves also kept the box read for most 2D Adaptive plans, and nothing said so.
- A fix of the lead-out of Keep down in this change. It changes the stated Keep down link too, so it has its own issue (#8250).
- Keep the box read for each Arc entry, to prevent the new dives: most Arc entries fit, and they would keep their air pass.
- Extend the band proof to all entries: it refuses vertical arcs by design (#7205), and it covers picked rings only.

**Cost to change.** The read is in `stock_sim/swept_top.rs`, `top_stock/swept_read.rs` and `level_stock.rs::reread`. When #8250 is fixed, `stay_down_top` can go. When the arc to the next level cuts no deeper than one stepdown (#8267), `reads_along` can go.
