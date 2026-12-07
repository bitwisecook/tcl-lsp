# #2117 W210 ownership review

Ran the existing CLI without rebuilding against all six transcriptions under
both profiles. The archived CLI JSON reports the same four findings on both:
imported exact warns about err, imported missing warns about err and missing,
and imported early warns about err. The three corresponding qualified files
have no findings, including the qualified missing control. Earlier settled
LSP and pinned Tcl receipts are in the parent directory. The staged LSP test
asserts the missing control only for the imported spelling. The qualified
missing discrepancy is independently reproducible and merits the same guard
when a fix is available.

## Location of the information loss

- The registry describes tcltest::test as Structural. For the qualified
  Barrier, uses_in_barrier calls scan_command_words, which skips its literal
  Body arguments through structural_body_indices before producing uses. The
  late W210 barrier suppression cannot have suppressed a read whose SSA use
  never existed. The branch for generic opaque barriers still matters to
  other callers.
- For the imported raw Call observed here, scan_command_words sees an
  undescribed spelling and contributes names through braced_word_class,
  which consults script_binds_name. By that point it has a word/name pair
  rather than the execution site of the read. The analyser's Test-specific
  arm of barrier_body_locally_sets can recover the registry identity, but
  it receives the same coarse host statement and name. Recognising the
  imported canonical identity in SSA alone would make it take the qualified
  structural skip and lose the current genuine findings.
- Narrowing a host statement to a source token during emission is too late.
  It finds a spelling and cannot reconstruct whether that spelling ran
  before or after a write, in a different path, or in Tcl data.

## Why the local candidates fail the guards

- Updating script_binds_name to recognise a nested resultVar sees both the
  exact and early read as bound. It also leaks the false-negative change into
  undescribed commands and opaque interpreter bodies that share the query.
- Exposing qualified Body names to SSA and exempting any name with a write
  has the same early-read failure. Exposing them without distinguishing
  binding order reintroduces the screenshot false positive.
- Comparing the first read and write offsets in the entire test body does
  not prove they execute on the same path. Pinned Tcl 8.6.18 and 9.0.5 agree
  on the added controls: an earlier eager read in the same command fails,
  reversing the eager order passes, and a skipped branch does not provide a
  binding. A setup that appears after the body in argv binds before the
  body executes.
- Applying existing closed-frame lambda diagnostics independently to a test
  body would start with the wrong bindings. Tcltest uses uplevel 1 for
  setup/body/cleanup, so the body can also read values from the caller and
  the earlier phase. The added setup control exercises that transfer.

The existing ir_helpers evaluated_command_substitutions_with_replay owner
has command evaluation order and structured registry write projections; it
does not provide the invocation's enclosing Tcltest phase and body CFG
paths, or every source-level variable read keyed to the write. The analyser
already has the body resolver and read spans, but its syntactic walk is not
a reaching-definition proof. A complete change must connect those facts at
the resolved Test-body boundary while the caller's bindings and the ordered
read sites are available. No fix patch was staged under the constraint
against widening the W210 dataflow. No Cargo, git mutation or checkout edit
was needed for these checks.
