## #7370 - For listed settings, the 2D level read looks along the plan, not over its box

**Decision.** `LevelStock::reread` first reads the stock at the start over the XY box of the first plan, as before. For the settings on a list (`top_stock::reads_along`), with default area controls and a centre-cutting flat or bull-nose end mill, where stock over the Top stands in that box, it reads the stock along the plan. Each other setting keeps the read over the box, and its moves. Each move gives one capsule for each chord (`Move::chords`), grown by the tool radius and, on an XY arc, by the chord's sagitta and the radius mismatch (one function, `swept_read::chord_sweeps`, shared with the #7205 band proof). A vertical-plane arc gives one capsule that holds its whole circle. The lower of the two reads sets the levels, so a level can only go where the box held stock that the tool does not meet. The second plan is kept when its own capsules meet no stock over the laid top and over the Top.

**Why.** The box holds corners where the tool does not go. With stock at such a corner, the level at Top stayed and ran in air. With the level link Auto or Keep down that pass took the only lead-in, and the tool went down at the wall to the first cutting level. The input of the issue (entry Plunge, no lead) was already right on `main`: the band read of #7275 covers it. What gets better is the Ramp and the Helix entry, which take the box read.

**The cells near each capsule.** `stock_sim::swept_top` tests only the grid cells near each capsule: every cell whose centre lies within one cell diagonal of it, the law of `region_top`. No polygon is built. A capsule meets each grid row in one interval, and each cell is read once. The cost follows the rows of the capsules, and not the box of the path times the corners of a polygon.

**The level link Auto keeps the box figure.** `contour_stay_default::promote` turns Auto into Keep down when the flutes reach from the stock top to the bottom. With Keep down the one lead-out runs at the bottom, and it can cut stock beside the ring that no level cut (#8250; fixed since by #8266 for the levels that stay down). A lower stock top would turn Auto into Keep down more often. The plan thus carries two tops (`LaidTop`): `Approach::stock_top` from the read along the path sets the levels, and `Approach::stay_down_top` from the box sets the link. Where the box of the second plan reads higher than the box of the first, the arm plans again with the raw top for the link: `main` refused that second plan and kept the raw top. The pin `a_lower_level_read_does_not_make_auto_stay_down` measures the axial engagement of each move.

**A list, not exceptions.** A pass at Top that runs in air can hide a fault of the generator: the next descent is then only one stepdown deep. Three such faults came out one after the other: the lead-out of Keep down (#8250), the arc to the next level (#8267), and the ramp on a ring with rounded corners (#8330). So the read along the plan is not on for all settings with exceptions. It is on only for the settings that a sweep of generated paths covers. `reads_along` names each field of the four kinds, so a new field does not compile before it has its place. The lead-out shapes and tool kinds have exhaustive matches, so a new shape or tool kind needs an explicit verdict.

| Setting | Listed | Not listed |
|---|---|---|
| Kind | 2D Contour on picked closed rings, 2D Offset, 2D Adaptive (Spiral), Circular (Auto pass start) | Contour on a sketch, on an open boundary, with open runs, or on a ring inside a bore |
| Entry | Ramp, Helix (2D Adaptive: Helix) | Plunge, Arc |
| Transition | none, Plunge, Ramp, Helix | Arc; 2D Offset entry Ramp with transition Helix |
| Level link | all, for 2D Contour also Auto | - |
| Contour lead-in | none, linear, perpendicular | arc, tangential |
| Contour options | equal steps, overlap, existing lead-out shapes, lead extension | Blend turns, tabs, lead height, control compensation, finish passes, chain rows, picked points, tolerance over 0.01 mm |
| 2D Offset and 2D Adaptive | Blend turns off | Blend turns on |
| Area controls | exact default | any Boundary control or Do not touch setting |
| Tool | centre-cutting flat end mill or bull-nose | every other kind, or a non-centre-cutting tool |

A Plunge entry is not listed: a lower first level gives a deeper first plunge where the transition is a ramp. An arc lead-in is not listed: the shank law then named more hits. A tolerance over 0.01 mm is not listed: the ramp then meets a rim of about that width. A tool that is not centre-cutting is not listed.

The second measurement, on 5a8463d966 found 2D Offset with Blend turns could cut 5.000 mm at stepdown 4 on a sharp triangle (P350-27), and Offset with entry Ramp and transition Helix gave 15 new axial dives (P65-33 is a 2 mm dive). Adaptive Blend turns had only 47 cases that lost Top, so it too keeps the box read. All three cases with new warnings in that review had a protected face. Any nondefault area, including Do not touch, now keeps the box read. These restrictions preserve the previous generator and box-read behavior.

**Safety.** A level is removed only when the grid of the program ahead shows no stock over the Top under any capsule of the plan. Every move counts, rapids included. An arc with no radius, a number that is not finite or a cell with no verdict gives no reading, and the box read stands. The original author sweep of 67680 cases compared `main` c7095fdd80ecf0010415e269025e9d472db8911c and the then-current change: the axial engagement of each move, on the height grid that the program ahead left, for each plane and not only for the deepest move of a case. The counts below are historical measurements of that sweep, before the final second measurement narrowed the list.

| Cases | Count | Result |
|---|---|---|
| Not listed | 57737 | the same moves as `main`, in each case |
| Listed | 9943 | 4329 have no level at Top now (3193 Contour, 680 Circular, 399 2D Offset, 57 2D Adaptive) |
| Listed, with a new move over the stepdown on any plane | 0 | in the author's sampled tool, parts, settings, and grid |
| Listed, with a deeper rapid, a new or deeper axial dive, or a new warning | 0 | in that same sample, relative to main |

The author sweep has parts with outside corners (no acute corner), an inside corner, a round part and a hole; cleared bands of 0 to 10 mm; flutes that end under the stock top and flutes that reach over it (Auto then stays down on one ring). It used one flat end mill of 6 mm and a grid of 0.5 mm: a rim thinner than a cell can be missed. 21314 planes were over the stepdown on `main` and the same number on the measured change. The zero counts describe differences within that sample only. They are bounded by the tool, geometry, settings, grid resolution, and comparison metric; they give no general gouge, rapid, entry or warning guarantee. The later review used six flat and bull-nose tools, sharp triangles, thin rims, protected faces and flipped setups and found the regressions above. The repair deliberately reduces the list; it makes no claim to repair existing generator faults.

**What the box read keeps.** Where the setting is not listed, the rule of `main` for the second plan stands too: it is kept only when both boxes read the same top. For a listed setting, a second plan with more dives of the kind that `StandInDive` names than the first plan is not kept.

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

**Stamp.** The scoped salt `stamp_7370` makes the caches of the Contour, 2D Offset, 2D Adaptive and Circular operations with a Ramp or a Helix entry read Stale once, but only when an operation that cuts, or a carry, is ahead (`rest::prior_digest`). Without one the read does not run (`LevelStock::may_read`), so the output cannot change. A bump of `GENERATOR_OUTPUT_VERSION` would also stale every other operation, whose output does not change. The salt covers more than the list, because the entry is the one setting that both read in the same form.

**Considered and dropped.**
- One polygon union of all capsules, read with `region_top` (the first form of this change). It tested each cell of the box against each corner of the union. Its limit of 4000 moves also kept the box read for most 2D Adaptive plans, and nothing said so.
- A fix of the lead-out of Keep down in this change. It changes the stated Keep down link too, so it has its own issue (#8250).
- The read along the plan for all settings, with an exception for each fault. Three rounds of measurements each found a new combination.
- Extend the band proof to all entries: it refuses vertical arcs by design (#7205), and it covers picked rings only.

**Cost to change.** The read is in `stock_sim/swept_top.rs`, `top_stock/swept_read.rs` and `level_stock.rs::reread`. When #8250 is fixed, `stay_down_top` can go. A setting goes on the list with a line in `along_list.rs`, a row in its table pin, and a sweep that shows no new move over the stepdown and no new dive.
