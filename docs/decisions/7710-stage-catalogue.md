## #7710 - the path kernel publishes its stage catalogue

**Decided.**

- `camcraft_pathkernel::catalogue` lists each `Stage` value (12 on main:
  Recipe, Region, Guide, Order, Load, Link, Entry, Exit, Boundary, Distance,
  Finish, Fit) with its input, output and parameter ports, read off the stage
  traits and functions (`GuidePlanner::guide`, `boundary_field`, ...).
- A port is a name and a Rust type. The type is `std::any::type_name` of the
  kernel type, so the compiler checks that each named type exists. Dropped:
  port types as free text, which nothing checks; one enum of port kinds,
  which the stage PRs would have to keep in step by hand.
- The pin lists the `Stage` values in a match with no wildcard, so a new
  value does not compile there until it is listed, and then the test fails
  until the stage has exactly one row. Checked by hand: with the Fit row
  removed, the test fails with "the stage Fit has 0 catalogue rows".
- The port names are the parameter names of the stage functions. The
  design note (`custom-ops.md`, section on open points) leaves the Rust port
  names to each stage PR; a stage PR that renames a parameter renames its
  port.

**Not covered.** The k0 stages that have no `Stage` value on main yet
(Hairpin, the Seed stage, the converter) get their rows with their values.
`custom-ops.md` still says "eight values"; main has twelve.

**Cost to change later.** Low: one table, one test.
