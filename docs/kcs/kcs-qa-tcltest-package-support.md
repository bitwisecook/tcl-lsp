# KCS: How well does tcl-lsp understand the tcltest package?

> **Audience:** User
> **Type:** Q&A

## Applies to

VS Code, Zed, JetBrains, Neovim, Helix, Emacs, Sublime Text, tcl-lsp CLI

## Question

When I `package require tcltest`, does the language server understand `test`,
`configure`, and the rest of the tcltest commands — and does it track how they
differ between Tcl versions?

## Answer

Yes. Once a document does `package require tcltest`, the whole tcltest command
surface activates: the functional commands (`test`, `cleanupTests`,
`makeFile`, `runAllTests`, …), the configuration commands (`configure`,
`customMatch`, `testConstraint`, …), and the deprecated convenience commands
(`verbose`, `match`, `skip`, `debug`, `bytestring`, …). Hover, completion, and
the diagnostics for arity, options, and script bodies all work on them.

### Options are modelled, not guessed

The `test` and `configure` commands carry their full option list, so
completion offers each option with a short description and the analyser
recurses into the script-valued options (`-body`, `-setup`, `-cleanup`, and
`configure -load`) to report nested diagnostics.

```tcl
package require tcltest
namespace import tcltest::*

test math-1.1 "addition" -setup {
    set a 2
} -body {
    expr {$a + 2}
} -result 4
```

### Imported commands get the same checks

`namespace import tcltest::*` makes `test` the same command as
`tcltest::test`, so an imported call gets every check its qualified spelling
gets: argument counts (`test onlyname` is `wrong # args`), version gating, and
option gating. An import is in effect only where Tcl applies it: in the
namespace that made it and, for an import at global scope, everywhere.

Option completion, signature help, references and rename follow imports too. A
matcher registered with `customMatch exact-ish myMatcher` counts as a use of
`myMatcher`, so renaming the procedure also changes the registration.

### Options in one word

tcltest also accepts all options of a test as one list, and such a test is
checked, highlighted and followed by references and rename in the same way:

```tcl
test math-1.2 "addition" {
    -body {expr {2 + 2}}
    -result 4
}
```

The list is read when it is written literally in braces. Checks that follow a
variable's value, such as W210, do not look into it.

### Mistakes that tcltest reports late or never

| Code | Mistake | What tcltest does |
| --- | --- | --- |
| [W154](codes/kcs-diagnostic-w154-test-call-refused.md) | An unknown option, an option without a value, a wrong number of words | Stops the file with an error |
| [W155](codes/kcs-diagnostic-w155-unknown-match-mode.md) | A `-match` name that neither tcltest nor `customMatch` defines | Stops the file with an error |
| [W156](codes/kcs-diagnostic-w156-unknown-return-code.md) | A word in `-returnCodes` that is no return code | Fails the test, or ignores the word |
| [W157](codes/kcs-diagnostic-w157-undefined-test-constraint.md) | A constraint that nothing defines | Skips the test in every run |
| [E208](codes/kcs-diagnostic-e208-invalid-regular-expression.md) | An expected value that is no regular expression, with `-match regexp` | Fails the test |

For match modes and constraints, tcl-lsp also reads the helper files that the
test file sources, and the files that source the test file. If one of them
can't be found, or defines a name that is computed, there is no W155 or W157.

### Constraints, match modes and test names

A constraint (`testConstraint net …`), a match mode (`customMatch near …`) and
the name of a test are symbols. Go to definition, find references, highlights,
hover and rename work on every word that names one: in `-constraints {net &&
!slow}`, in `-match near`, in `[testConstraint net]`, in the older form without
option names, and where all options are one word. Completion offers the
constraints and match modes that are defined, tcltest's own included.

Constraints and match modes are followed through the files a suite is linked to
by `source`, such as a helper that defines them for every test file. Files
without such a link do not share them. A test belongs to its own file.

Rename refuses, and says why, when it would change what the suite does: the name
is tcltest's own (`unix`, `glob`), the new name exists already, no definition is
known, or a word names it without spelling it (`testConstraint $c 1`). It also
refuses when a file of the workspace names it in a place the rename does not
change, such as `::tcltest::testConstraints(net)`, `configure -constraints net`,
or a `configure -match` or `-skip` pattern that takes the test under one of the
two names only. The message gives the file and the line. A new
name for a constraint can have letters, digits, `_` and `.`. If two tests in a
file have the same name, only the one at the cursor is renamed.

### A test that expects an error

Many tests exist to prove a command fails. When a test's `-returnCodes` is a
literal list that admits an error (`error`, `1`, `{ok error}`), or it asks for
an `-errorCode` other than `*`, a diagnostic
in its `-body` that predicts a runtime error (wrong argument count, an unknown
subcommand, a command missing in this Tcl version, …) is shown as a hint, with
the note "expected: the enclosing test accepts an error from this script".
Style and quality findings stay at their usual severity, and so does anything
in `-setup` or `-cleanup`, or in a test whose codes are computed (`$codes`) or
omitted. A `-body` built by substitution (`-body [set]`, `-body "list [set]"`)
is not demoted either: Tcl evaluates the substitution before the test runs, so
the test never sees that error.

The same goes for a script that a test runs through `catch`, as in
`test t-1 {} {list [catch {string length} msg] $msg} {1 …}`. The note then
says "the enclosing test catches errors from this script". A `catch` outside a
test keeps its usual severity.

An imported `test` is checked against tcltest's spec only where the import
wins. A `test` proc in the calling namespace shadows a global
`namespace import ::tcltest::*`, and the call is checked against that proc.

### Tcl-only, never iRules or iApps

Every tcltest command, and every internal `test*` command, is available only
under a real Tcl core version (8.4 through 9.1). None of them appear in the
restricted F5 iRules or iApps dialects, which have no tcltest, so they are not
offered in completion there and using one is flagged.

### Version awareness

The registry knows which tcltest ships with which Tcl release, read from each
release's `package require tcltest`: 2.2.11 with 8.4.20, 2.3.8 with 8.5.19,
2.5.11 with 8.6.18, 2.6.1 with 9.0.5 and 2.6.0 with 9.1.0. It gates the
surface accordingly:

* `test -errorCode` is offered only when the resolved tcltest is 2.5 or newer
  (Tcl 8.6+); a `package require tcltest 2.3` document does not see it.
* `bytestring` is dropped under Tcl 9.0, where the package no longer defines
  it.

### Running a file with `tclsh` or with `tcltest`

`tclsh all.test` and `tcltest all.test` are not the same. Three things share a
name:

| | What it is |
| --- | --- |
| the `tcltest` package | Tcl code that gives `test`. Any shell can require it |
| the `tcltest` shell | `tclsh` linked with Tcl's C test commands. `make tcltest` in the Tcl sources builds it, and `make test` uses it |
| the `Tcltest` package (8.x), `tcl::test` (9.x) | What the `tcltest` shell calls those commands. No other shell can load it |

The shell has 72 (8.4) to 112 (9.1) commands of its own (`testobj`,
`testchannel`, `testthread`, `lgen`, …) and they are there from the start, before
any `package require`. Tk does the same: `make tktest` builds `tktest`, a `wish`
with `Tktest` (8.x) or `tk::test` (9.x). The Tk commands are not modelled yet.

Tests of these commands guard themselves, so that `tclsh` skips them:

```tcl
testConstraint testobj [llength [info commands testobj]]
test obj-1.1 {} -constraints testobj -body {testobj freeallvars} -result {}
```

A file that looks for a command this way, requires the package, or runs
`load {} Tcltest` gets no W120 for it. Without any of these, W120 says that the
command exists only in the `tcltest` shell.

`tcl test FILE` runs a file in the newest `tclsh`, as most projects want. When
it skips tests for want of these commands, it says how many and which shell has
them. `tcl test --shell tcltest FILE` runs them there. It looks in `TCL_VENV`,
beside `tclsh`, and on `PATH`; `--tclsh PATH` names a shell of any kind.

The registry follows that split. A harness command is available only to a
document that does `package require Tcltest` (8.x) or
`package require tcl::test` (9.x), as Tcl's own test files do, and only in
the releases whose executable has it. For example
`teststaticlibrary` is Tcl 9.0+ while its old name `teststaticpkg` is 8.x
only, and `testcmdobj2` exists in the 9.0 build alone.

The list is checked against the executables: the test
`tcltest_harness_oracle` compares the registry with the command list
`scripts/capture/tcltest_harness_surface.sh` reads from each release's
`tcltest` binary. Windows-only commands (`testappverifierpresent`,
`testhandlecount`), `procbodytest`, `tcl::test::build-info` and the
`T1`-`T3` math functions are not modelled.

### Jim Tcl

Jim ships its own small tcltest, version 1.0, in `tcltest.tcl`. Its commands
(`test`, `needs`, `constraint`, `testreport`, …) are global procedures rather
than a `tcltest::` namespace. Jim's suites load it with
`source [file dirname [info script]]/testing.tcl`. When that file is part of
the workspace, the editor resolves these commands to its procedures, as it
does any procedure in another file. On its own the file draws only W123
hints.

## See also

- [kcs-howto-add-command-registry-package.md](kcs-howto-add-command-registry-package.md)
  — how registry support for a Tcl package is added.
