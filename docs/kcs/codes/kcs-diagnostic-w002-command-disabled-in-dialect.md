# KCS: W002 — Why is a command disabled in the active dialect?

> **Audience:** User
> **Type:** Diagnostic

## Applies to

all-editors, diagnostic, command-walk

## Profiles

default

## Question

Why does the analyser warn that a command is disabled in the current dialect?

## Why

Some Tcl dialects (e.g. iRules) deliberately restrict the set of available commands. Using a disabled command will fail at runtime in that environment, even though it works in standard Tcl.

## Symptoms

- A yellow squiggle appears under the command name (or, for a version-gated
  subcommand such as `package files`, under `command subcommand` together),
  with a message like "'exec' is disabled in the active dialect profile
  (available in: Tcl 8.4, Tcl 8.5, Tcl 8.6, Tcl 9.0, Tcl 9.1)". The
  "available in" list is read straight from the command's registry entry, so
  it names every dialect the command actually works in — a quick way to tell
  whether switching the file's dialect would fix it.

## Example that triggers it

```tcl
# tcl-dialect: f5-irules
exec ls /tmp
```

The analyser reports **`W002`** on the `exec` token.

## Fix

```tcl
# Remove or replace with a dialect-appropriate alternative.
log local0. "listing not available in iRules"
```

Use only commands permitted by the active dialect.

W002 only fires for a **literal** command name that the registry can
statically resolve as *known somewhere, disabled here* — a `$var`/`[cmd]`
command head is a runtime dispatch (see W307's KCS note instead), and a call
that resolves to a same-file `proc`, `interp alias`, static `rename` target,
`TclOO`/snit/itcl class, `namespace ensemble create` namespace, or `#
tcl-lsp: stub` declaration is never flagged — Tcl resolves the call to that
definition, not to the disabled builtin, so there is nothing to warn about.

Workspace definitions count too. When the editor, or `tcl diag` given
several files, knows another document that defines a proc, class or command
link the call resolves to, the W002 is dropped. Jim's test files are the
common case: they call `::tcltest::cleanupTests`, which the `tcltest.tcl` they
`source` defines. The call is settled through its own `Tcl_FindCommand`
candidates (the lookup go-to-definition uses), and only a definition in
*another* document counts: this document's own definitions were already
judged in source order. A proc that merely shares the command's bare tail in
some other namespace does not drop it.

W002 also needs the dialect that has the command to be **related** to the
document's own. A `tcl8.4` document writing a `tcl8.6` command, a `jim`
document writing a Tcl command Jim's roster omits (`coroutine`), and a
`tcl8.6` document writing an iRules command are related: the command exists
on the document's own derivation line, so W002 says it is disabled here. A
name only an unrelated environment offers — Expect's `system` in a `jim`
document, where neither Jim's ancestry nor a shared package ecosystem reaches
Expect — is not disabled, it is unknown: the analyser reports
[`W123`](kcs-diagnostic-w123-unresolved-command.md) instead.

## How to suppress

Add `# noqa: W002` on the line **above** the offending command.

## Related

- [KCS codes index](README.md)
- [Diagnostics feature](../features/kcs-feature-diagnostics.md)
- [command walk](../../GLOSSARY.md#command-walk)
- Related codes: `W001`, `E001`
