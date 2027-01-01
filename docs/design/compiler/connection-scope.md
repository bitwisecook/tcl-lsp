# Connection scope — cross-event variable flow (iRules)

How variable flow between iRules `when` event handlers is tracked, so that a
variable set in one handler and read in another is not reported as a
read-before-set (W210) or a dead store (O109).

In iRules, `when` event handlers share a connection-scoped variable stack.
Variables set in `CLIENT_ACCEPTED` persist until the connection closes, so
reads in `HTTP_REQUEST` are legitimate — not read-before-set errors.
`ConnectionScope` analysis tracks this flow to suppress false positives.

Source: `rust/tcl-compiler/src/connection_scope.rs`

### Analysis flow

```
when CLIENT_ACCEPTED { set conn_start [clock seconds]; set count 0 }
when HTTP_REQUEST    { incr count; log ... $conn_start }
```

**Step 1 — `EventVarSummary` per handler:**

For each event, walk SSA blocks and record:
- `defs`: variables definitely assigned (any SSA version > 0)
- `uses_before_def`: variables some path reads before the handler writes them: a
  read of version 0, or of a version whose phis reach version 0, as at the head
  of `while {$n < 3} {incr n}`. The reads come from the def-use chains, so one in
  a condition, or in a `[…]` inside it, counts as one in a statement does. A
  script inside a command (`[catch {pool $v}]`) is asked instead which of the
  variables any event writes it may read (`script_mentions.rs`). A
  handler that may read a name nothing lists, through a computed name or a
  procedure it runs (`call $name`), reads every connection variable some event
  writes (`reads_unlisted_names`)
- `unsets`: variables explicitly unset

When an iRule defines multiple `when` blocks for the same event (possibly
with different priorities), each handler's summary is merged — defs, uses,
and unsets are unioned — producing a single combined summary per event name.

`CLIENT_ACCEPTED`: defs=`{conn_start, count}`, uses_before_def=`{}`
`HTTP_REQUEST`: defs=`{count}`, uses_before_def=`{count, conn_start}`

**Step 2 — Cross-event set computation:**

`build_connection_scope()` compares every pair of handlers. A store one makes
and another reads as it begins is kept when the reader may run after it:
- `CLIENT_ACCEPTED` defines `{conn_start, count}`
- `HTTP_REQUEST` uses-before-def `{count, conn_start}`, and does not fire before
  `CLIENT_ACCEPTED`
- Intersection: `{conn_start, count}` — these flow across events

Two handlers of one event are such a pair when the writer runs first, by
priority. BIG-IP refuses an iRule with two handlers for one event at one priority
(`Duplicate event`); for such a file the order is the place in it. A store is
also kept, without the consumer-side W210 suppression, when:
- its reader may run again, for the next request on the connection or after a TLS
  renegotiation (`EventRegistry::may_run_again`), whether the store is in the
  same handler or in a later event
- it is a `static::` name, which outlives the connection
- a script `after` leaves to a timer may read it, whichever event stores it and
  in whatever order

**Step 3 — Result:**

```rust
ConnectionScope {
    summaries: /* per-event EventVarSummary */,
    cross_event_defs: HashSet::from(["conn_start".into(), "count".into()]),
    cross_event_imports: HashSet::from(["conn_start".into(), "count".into()]),
    racy_static_defs: HashSet::new(),
}
```

### Effect on diagnostics

`CompilationUnit::connection_scope` carries the result (`Some` when at least
one `::when::*` procedure exists). Three consumers read it:

- **W210 (read before set)** — the analyser treats
  `cross_event_defs ∪ cross_event_imports` as defined inside a `::when::*`
  procedure (`when_proc_cross_event_names`, `analyser/diagnostics.rs`).
- **O109 (dead store)** and the other optimiser passes — `PassContext::cross_event_vars`
  holds the same names while a handler is processed.
- **IRULE4005** — reads `racy_static_defs`.

### The other iRules of the virtual server

The iRules of one virtual server share the variables too, and one document does
not show them. `UnitBuildOptions::other_irules` (`other_irules.rs`) carries what
the host knows. `tcl opt --all-irules` supplies `OtherIrules::Known`; every other
host leaves it `Unknown`, where any iRule may use any name. A known set answers
for a name by looking for it as a whole word in the other iRules' text, and
answers yes for every name when one of them reads or writes a computed name.

| Consumer | While another iRule may use the name |
|---|---|
| O126, O109, O108 | a store whose value a handler can end with stays (`left_to_another_irule`); O126 adds a comment if the set is unknown |
| O125, O127 | the store is not moved |
| Existence at a handler's entry (`ConnectionScoped`) | may be bound, so `info exists` does not fold and I230 is silent |
| O124 | the proc stays; it gets a comment if the set is unknown |
| W211, W220 | reported, and say that another iRule may read the variable |
| W210 | unchanged |

## Decision rule

- A new iRules event needs no change to `connection_scope.rs`. The firing order
  and `EventRegistry::may_run_again` decide whether a store can reach a
  reader; an event they do not list is taken to run again, which keeps stores.
  `EventRegistry::variable_scope_note` decides only what IRULE4005 reports.
- An `unset` is recorded in the handler's summary; it does not remove the
  name from `cross_event_defs`.
- Connection scope applies only to iRules. Plain Tcl procedures never use it.

## Related docs

- [Example 24 in walkthroughs](example-walkthroughs.md#example-24-connection-scope--cross-event-variable-flow-irules)
- [compiler-pipeline-overview.md](compiler-pipeline-overview.md)
- [side-effects-system.md](side-effects-system.md)
