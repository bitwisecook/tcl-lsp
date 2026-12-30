# KCS: W155 — Unknown tcltest match mode

> **Audience:** User
> **Type:** Diagnostic

## Applies to

all-editors, diagnostic, analyser, command-walk

## Profiles

default

## Question

Why does the analyser warn on the value of `-match`?

## Why

`-match` names the comparison between the expected and the actual result.
tcltest has `exact`, `glob` and `regexp`, and `customMatch` adds others. Any
other name makes `test` stop with an error, so the test does not run.

## Symptoms

- A warning over the value of `-match`.
- A run of the file ends with
  `bad -match value "globb": must be exact, glob, or regexp`.

## Example that triggers it

```tcl
package require tcltest
namespace import ::tcltest::*

test name-1 {starts with a} -match globb -body {set x abc} -result a*
```

## Fix

Use one of the three names, or define the comparison first:

```tcl
customMatch close {apply {{expected actual} {
    expr {abs($expected - $actual) < 0.001}
}}}
test third-1 {a third} -match close -body {expr {1 / 3.0}} -result 0.333
```

## Where it does not fire

The name can come from somewhere the file does not show. The check says nothing
when the file:

- sources another file, loads a library, or requires a package that tcl-lsp
  does not know;
- defines a comparison under a computed name (`customMatch $mode …`);
- uses tcltest's own variables (`CustomMatch`), or calls `loadTestedCommands`.

## How to suppress

Add `# noqa: W155` on the line **above** the test.

## Related

- [KCS codes index](README.md)
- [tcltest package support](../kcs-qa-tcltest-package-support.md)
- Related codes: `W154` (call refused).
