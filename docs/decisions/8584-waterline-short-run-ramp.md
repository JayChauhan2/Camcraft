## #8584 - Skip short open waterline ring runs that exceed the ramp lap cap

**What was decided:** Introduced `PlanError::RunTooShort` vs `PlanError::Refused(String)` in `crates/motion/src/finishing3d/rings_ramp.rs`. When an **open** run (after splitting/trimming) is too short for a certified ramp entry within `MAX_RAMP_LAPS`, `rings.rs` skips that run (emitting no unproved plunge) and logs a `note_lost` summary instead of emitting `"ramp entry at z ... refused: "` and letting `center_cut::guard_shaped` abort the entire operation. Closed rings and all safety refusals (overhangs, open edges, wall bites, zero ramp angle) keep `PlanError::Refused`.

**Why:** A single short open run left by column trimming hit `need / total > MAX_RAMP_LAPS`, which caused `guard_shaped` to abort the whole waterline finish even though the rest of the part was safely reachable.

**Considered and dropped:**
- Raising `MAX_RAMP_LAPS`: only delays the failure and creates huge move counts (#8583).
- Ignoring lap-cap notes in `guard_shaped`: could hide a refused closed ring or trigger an unproved straight-plunge fallback.

**Cost to change:** Low; if #8583 later starts ring ramps lower where stock is proved clear, fewer runs will hit `RunTooShort` and this skip remains a safe fallback.
