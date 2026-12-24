# 8737 - an empty middle setup leaves what it received

## #8737 - the carried origin is the setup the program last entered

**What was decided.** `setup_stock::carried_origin::walk` steps over a setup
the program never enters (no operation runs in it): when the walk would stop
at such a setup, it continues back to the setup the program last entered - or
to the first setup, which always starts the block. The hop the program really
takes (from the setup behind the skipped one to the target) is checked like
every other hop, so a refused carry still fails closed. The skip applies only
while the program has operations: a document with no operation at all keeps
the declaration-driven stop, because there the sim walk has no step and the
case is #8681 ("the simulation starts from an old copy when no earlier setup
has an operation"), which the issue names as a different fault.
`setup_stock::incoming` (the program sim) and `setup_stock::effective_stock_aabb`
(the block the heights stand on) then read the same block.

Two existing readings change with it, both pinned by tests updated in this PR:
the tail of `three_setup_carry_skips_unused_saved_stock_on_intermediate_setup`
(`crates/app/tests/setup_stock_source.rs`) asserted that an empty setup with
its own saved stock stops the carry (Setup3 reads its unused block) - the
fault this issue reports: a height standing on a block the sim never cuts. It
now asserts Setup1's block, the one the sim reads in the same test. The stop
at a middle setup the program DOES enter (one with an operation) is unchanged
and pinned by a new test in `crates/app/tests/setup_stock_skip_empty.rs`. A
scout sweep of every test touching `FromPrevious` or the carried-origin
readers found no other test pinning the old stop.

**Why.** The issue's chain: Setup1 (60x60 stock + Face), Setup2 copied from
Setup1 with no operation, Setup1's stock grown to 90x70 at X10 with the Face
regenerated, then Setup3 from Setup1 flipped over X taking "what Setup2 leaves
behind". The simulation walks the program's operations: the empty Setup2 is
never a step, so Setup3 receives what Setup1 left (90x70), while the
declared-chain walk stopped at Setup2's stale 60x60 copy - and the stock
heights could stand on a block the simulation does not cut, the danger the
issue names. A setup the program never enters cuts nothing, so what it
"leaves behind" is what it received. The issue's open point ("does Setup3 take
the block of the empty Setup2, or what the last operation before it left?")
resolves to the latter: the simulation is the ground truth for the material,
and the heights must stand on the block the simulation cuts (Prime Directive:
correct output or a visible refusal).

**Considered and dropped.**
- *Read Setup2's block (the literal "what Setup2 leaves behind")*: the heights
  would stand on a block no operation cuts and the two reads would still
  disagree - in the unsafe direction. Dropped.
- *Skip never-entered setups even when the program has no operation at all*:
  the sim's origin for a no-operation document is its own broken case (#8681),
  and the UI height-memo tests (`crates/ui/src/height_memo_chain_tests.rs`,
  #8491) pin the declaration-driven heights of a no-operation fixture - an
  unconditional skip would break them and change a surface this issue does not
  report. Dropped; the guard is `entered_setups` being non-empty. A boundary
  test in `setup_stock_skip_empty.rs` pins that a no-operation program keeps
  the declaration-driven stop until #8681 decides.
- *Mirror the simulation's walk exactly (planned cuts only)*: the entered-set
  test uses each program operation's effective setup (`setup::operation_order`),
  not the planned cut list. A setup with only probe or torch operations counts
  as entered here, while a sim with a non-empty plan does not make it a step.
  That edge (a probe-only middle) diverges the same way before and after this
  fix; settling it would run `plan_program` on the hot heights path. Dropped
  as out of scope for the reported fault.

**What it would cost to change later.** The skip lives in one function
(`carried_origin::walk`) and one helper (`entered_setups`); every caller
(`carried_origin_stock`, `effective_stock_aabb`, `carried_origin_has_stock`,
the entity and facet readers) goes through them, so reverting is a revert of
that one function. The `describe` text ("What Setup2 leaves behind") is
unchanged: it is literally true - an empty setup leaves what it received.

## #8737 - the origin walk lives in its own module

**What was decided.** The walk (`carried_origin::walk`) and its helper
(`entered_setups`) moved out of `crates/app/src/setup_stock.rs` into
`crates/app/src/setup_stock/carried_origin.rs`. The fix adds about 20 lines
to a 399-line file, which would push it past the 400-line law; the walk is
one concern (which setup's block the carried read stands on), so the split
follows that seam. `setup_stock.rs` stays at 371 lines and keeps every
public name: the two callers (`carried_origin_has_stock`,
`carried_origin_stock`) call `carried_origin::walk`, and no public path
moved. The flat file with a same-name directory matches the crate's
existing module layout (`accessory.rs` + `accessory/`, `chip_pair.rs` +
`chip_pair/`).

**Why.** **400-line files** (docs/process/code.md): no source file grows
past about 400 lines; split it along the domain seam. The seam is the
carried-origin concern, which the issue itself names.

**Considered and dropped.**
- *Keep the fix in `setup_stock.rs` and trim comments to stay near 400*:
  the file would sit at the limit with the thinnest documentation of the
  fix's reasoning, and the next change to the walk tips it over again.
  Dropped.
- *Move the whole carried-origin reader cluster (the `effective_stock_*`
  readers too)*: a larger diff for the same law; the readers keep their
  module and their public paths. Dropped; the walk alone is the seam the
  fix touches.

**What it would cost to change later.** Moving the module back is a move of
one file plus the two call-site prefixes; the walk and the helper have no
other caller.