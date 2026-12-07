# Jim foreach code-action route reconciliation

## Production routing

An explicit LSP `languageId: "tcl-jim"` goes through
`Backend::dialect_from_language_id` → `resolve_language_id` → canonical
environment `jim`. A project file's `[project] dialect = jim` reaches the same
canonical environment through the folder/project dialect override after a
plain `languageId: "tcl"` defers to it. `jim.rs::project_configuration_selects_jim_for_a_plain_tcl_document`
already verifies that project result is `jim`.

The LSP code-action path does not use a physically projected profile registry.
`code_actions::extract_inline_actions` builds `CommandRegistry::build_default()`
and adds the iRules surface for the transforms. `inline_proc_in_program` gets
the grammar from `analysis.dialect`, so a Jim document reaches this transform
with Jim list rules. This is why the action is offered for `foreach` despite
the dynamic Jim `DialectProfile` having empty `base_layers`.

That profile-projected path is distinct: `CommandRegistry::project_for_profile`
loads only `profile.base_layers`, so it is not the LSP code-action path. The
environment-owned registry used by hover/analysis is distinct as well:
`store_profile("jim")` falls back to the plain Tcl catalog, the Jim core
surface is layered on, and `ContextRegistry::assemble` applies Jim's inherited
surface roster. The fresh hover receipt shows the inherited foreach row.

The old unit helper `refactor::test_registry()` is a generic default registry;
its foreach entry matches the code-action path's generic command availability.
It is a suitable focused consumer test when analysis uses the Jim profile, but
an ordinary LSP code-action integration test better pins language/project
routing and the user-visible disabled action. No registry surface change is
needed. Treat the unconditional per-action generic registry build as a
separate possible performance/correctness cleanup, outside #2253.

## Exact behavior witness

Source (without the shebang so the project setting is the selector):

```tcl
proc loop {} {
    foreach {"a b} {1 2} {}
}
loop
puts [list [info exists {a b}] [info exists a] [info exists b]]
```

Before the fix, the tcl-probe action under `tcl-jim` and `tcl8.6` is the same
enabled edit (`jim-foreach-raw-action-tcl-jim.json` and
`jim-foreach-raw-action-tcl8.6.json`). With an explicit project dialect `jim`,
the expected new behavior is a disabled inline action whose reason says the
body binds a foreach variable. Under Tcl 8.6 the action remains enabled:
Tcl rejects this malformed list before binding, so moving the command keeps
the runtime error.

Native receipts for the shebang version of this same witness's side effect:
Jim 0.81 and 0.84, original → transformed stdout `0 0 0` → `1 0 0`, status 0
and empty stderr; Tcl 8.6 and 9.0, original and transformed both fail with
`unmatched open quote in list`, status 1. Files are `foreach-jim081-*`,
`foreach-jim084-*`, and `foreach-tclsh{8.6,9.0}-*`.

`jim-foreach-e2e.patch` stages two narrow LSP integration tests: project
`dialect = jim` must refuse the edit, while explicit `tcl8.6` keeps it
available. It is off-tree and was not compiled or run.
