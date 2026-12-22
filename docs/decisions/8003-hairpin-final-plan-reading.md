# 8003 - the hairpin stage reads the final plan, and the retry view is one named call

## #8003 - the final-plan reading and the retry helper (review follow-ups of #7982)

**What was decided.** Two changes in `crates/pathkernel/src/hairpin/`, both from the counted
review of the merged PR #7982 (issue #8003, effort:low):

1. The stage reads the final plan one more time. After the retry loop, `hairpin()` calls
   `final_plan_load`, which reads every stroke of the plan once with `load::over` against the
   strokes of the earlier fronts as the plan keeps them. A point above the depth limit refuses
   the plan with `HAIRPIN_LOAD`, the same refusal the in-loop reading gives.
2. The retry is one named call. `retry_fit` builds the view (`strokes_for_retry`) and fits over
   it; `hairpin()` calls `retry_fit`. The reviewer's first option for finding 2.

**Why.** Finding 1: the "Done means" of #7939 asks for a reading only against paths that are in
the final plan. The view drops the biarc of the one stroke the retry follows, but `load::over`
reads all strokes of the earlier fronts, so a biarc that a later retry on the same front drops
was still counted by the readings of that front. The post-loop reading closes the hole for the
plan itself: any load the final plan holds is read against the final plan, whatever the in-loop
readings counted. Finding 2: the test suite pinned `strokes_for_retry` but not its use in
`hairpin()`; the reviewer's mutation (retry call back to `&strokes`) kept all tests green and
showed only as an unused-`view` warning. With `retry_fit`, the use of the view is one named
call, and a test calls the helper.

**What was considered and dropped.** A behavioural law that tells the view from the raw strokes
through `hairpin()` was dropped: the reviewer's sweep of 13 plans (10 with dropped biarcs) found
no plan above the limits, so no fixture today flips its result when the view is dropped; building
one needs a pocket where the dropped biarc covers a point over the limit on the retry's moves,
which is geometry research beyond an effort:low review follow-up. The residual mutation space is
covered by three backstops instead: `clippy -D warnings` (an unused `view`, or a dead
`strokes_for_retry`, stops the quick tier); a dead `final_plan_load` if its call is removed
(dead-code warning); and the post-loop reading itself - a mutated in-loop reading can only be
more permissive near a dropped biarc, and the post-loop reading sees the plan without that
biarc, so a load the mutated reading wrongly covered is refused there. The helper test pins the
copy contract (the stored strokes stay unchanged) and the plain fit at front 0; the existing
load.rs test pins the view builder directly.

**What it would cost to change later.** If a plan above the limits is found, one law asserts the
refusal by name; the check, the helper and the refusal text are in place. No API or plan-shape
change is needed.