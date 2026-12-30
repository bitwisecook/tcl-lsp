# KCS: W157 — Undefined test constraint

> **Audience:** User
> **Type:** Diagnostic

## Applies to

all-editors, diagnostic, analyser, command-walk

## Profiles

default

## Question

Why does the analyser say that nothing defines my constraint?

## Why

A test runs only when all its constraints hold, and a name that nobody defined
does not hold. tcltest gives no error for it: a misspelt constraint skips the
test in every run, and the run still counts as good.

Some suites use such a name on purpose, to switch a test off
(`-constraints bug_3057639`). So the report is a warning only when the name
looks like a spelling mistake of a defined one (`unixx` for `unix`), with a
quick fix. For any other name it is a hint.

## Symptoms

- A warning or a hint over the name in `-constraints`, or in the third word of a test
  without options.
- The test is always counted as skipped.

## Example that triggers it

```tcl
package require tcltest
namespace import ::tcltest::*

test path-1 {unix paths} -constraints unixx -body {file join a b} -result a/b
```

## Fix

Correct the name, or define the constraint in the file:

```tcl
testConstraint hasGit [expr {[auto_execok git] ne ""}]
test git-1 {runs git} -constraints hasGit -body {exec git --version} \
    -match glob -result {git version*}
```

## Where it does not fire

tcl-lsp also reads the files that this file sources, the packages it requires,
and the files that source it. The check says nothing when one of them:

- sources a file that is not found or whose name is computed, loads a library,
  or requires a package that tcl-lsp cannot find;
- defines a constraint under a computed name (`testConstraint $name 1`);
- uses tcltest's own variables (`testConstraints`), or calls `loadTestedCommands`.

An expression (`{unix || hasGit}`) is not checked, because the test can run
without that name.

`tclsh file.test -constraints NAME` defines the constraint for one run.

## How to suppress

Add `# noqa: W157` on the line **above** the test.

## Related

- [KCS codes index](README.md)
- [tcltest package support](../kcs-qa-tcltest-package-support.md)
- Related codes: `W154` (call refused), `W155` (unknown match mode).
