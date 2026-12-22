## #7370 - The 2D level read looks over the sweep of the plan, not over its box

**Decision.** `LevelStock::reread` reads the stock at the start over the region that the tool's disc sweeps along the first plan, not over the XY box of that plan. Each move gives one capsule for each chord (`Move::chords`), grown by the tool radius and, on an XY arc, by the chord's sagitta and the radius mismatch (the same bound as the #7205 band proof, now one shared function `swept_read::chord_sweeps`). A vertical-plane arc adds its own box. The union is clipped to the box of the plan, so the read region is never larger than the old one: the read top can only stay or go down where the old box held stock that the tool does not meet. The second plan is kept when its sweep lies inside the sweep of the first plan, or when a read over the union of both sweeps gives the same top. This is the condition of main with "box" replaced by "sweep".

**Why.** The box holds corners where the tool does not go. With stock at such a corner, the level at Top stayed and ran in air. With the level link Auto or Keep down that pass took the only lead-in, and the tool went down at the wall to the first cutting level. All arms that call `reread` use the new read: 2D Contour on picked chains, sketches and open boundaries, closed rings that do not take the band proof (for example a ramp entry), 2D Offset, 2D Adaptive (Spiral, no rest) and Circular (Auto pass start).

**Safety.** A level is removed only when the grid of the program ahead shows no standing stock under any capsule of the plan. Every move counts, rapids included, as in the box read. Where a capsule cannot be built (an arc with no radius, a failed polygon) or the union fails, the read falls back to the box, so the old result stands. The unit pin `the_level_read_follows_the_sweep_not_its_box` puts one standing cell at each corner and at the middle of each edge of the box of a diagonal feed (the level goes), and on the sweep, at its edge and inside it (the raw top stays).

**Run time.** A plan with more than 4000 moves keeps the box read: the union of its capsules costs too much time, and the box holds the sweep. The measured time of the read is in the PR.

**Air-pass note.** `Air pass at Top Z:` stays. It can still occur where only one move (a ramp, a link) meets standing stock and keeps the level at Top for the whole pass. Its integration pin used the box case of this issue, which now has no air pass; a unit pin of the note (`an_air_pass_that_takes_the_lead_in_is_named` in `level_stock_tests.rs`) replaces it.

**Stamp.** The scoped salt `stamp_7370` makes the caches of the Contour, 2D Offset, 2D Adaptive and Circular operations read Stale once, but only when an operation that cuts, or a carry, is ahead (`rest::prior_digest`). Without one the read does not run (`LevelStock::may_read`), so the output cannot change. A bump of `GENERATOR_OUTPUT_VERSION` would also stale every other operation, whose output does not change. The stamp pins of the legacy open-chain Contours (Inside and Outside have a cut ahead) and the stamp line of the router demo project (its 2D Contour has a Drill and a Pocket ahead) are captured again; the moves of the demo do not change.

**Considered and dropped.**
- A grid walk along each move (no polygon union): faster on long paths, but a second reader of the grid next to `lowered_top`, with its own cell rules.
- Extend the band proof to all entries: it refuses vertical arcs by design (#7205), and it covers picked rings only.
- Leave the second-plan check on boxes: a second plan from a lower first level would then be checked against a larger region than the first read, and could be kept over stock that the first read did not look at.

**Cost to change.** The read is in two files (`top_stock/swept_read.rs`, `level_stock.rs::reread`). A faster union or a grid walk can replace `swept_region` without a change to its callers.
