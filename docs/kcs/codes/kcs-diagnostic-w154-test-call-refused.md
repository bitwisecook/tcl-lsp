# KCS: W154 — tcltest refuses the test call

> **Audience:** User
> **Type:** Diagnostic

## Applies to

all-editors, diagnostic, analyser, command-walk

## Profiles

default

## Question

Why does the analyser warn on an option of my `test` call?

## Why

tcltest stops with an error when a call has an option it does not know, an
option without a value, or, in the form without options, a wrong number of
words. The test does not run. An error at the top of a test file also ends the
file, so the tests below it do not run either. This happens even when a
constraint would have skipped the test.

## Symptoms

- A warning over the option, or over the start of the call.
- A run of the file ends with `bad option "-bdy": must be -body, …`,
  `list must have an even number of elements`, or
  `wrong # args: should be "test name desc ?options?"`.

## Example that triggers it

```tcl
package require tcltest
namespace import ::tcltest::*

test add-1 {adds} -bdy {expr {1 + 1}} -result 2
test add-2 {adds} -body {expr {1 + 1}} -result
```

## Fix

Write the option as tcltest spells it. Options cannot be shortened. For a
small spelling mistake a quick fix offers the right name.

```tcl
test add-1 {adds} -body {expr {1 + 1}} -result 2
```

## Where it does not fire

A call that gets its options from a variable (`test a b {*}$options`) is not
checked. An option at the end of a list in one word
(`test a b {-body {…} -result}`) has an empty value in tcltest, which is no
error.

## How to suppress

Add `# noqa: W154` on the line **above** the test.

## Related

- [KCS codes index](README.md)
- [tcltest package support](../kcs-qa-tcltest-package-support.md)
- Related codes: `W155` (unknown match mode), `W157` (undefined constraint).
