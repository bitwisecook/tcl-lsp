# KCS: W156 — Unknown return code in a test

> **Audience:** User
> **Type:** Diagnostic

## Applies to

all-editors, diagnostic, analyser, command-walk

## Profiles

default

## Question

Why does the analyser warn on a word in `-returnCodes`?

## Why

`-returnCodes` lists the ways the body may end: `ok` (or `normal`), `error`,
`return`, `break`, `continue`, or a number. tcltest does not check the words.
A misspelt one simply never matches, so a test that has only that word fails
whatever its body does.

## Symptoms

- A warning over the word in `-returnCodes`.
- The test fails, and tcltest says
  `Return code should have been one of: eror`.

## Example that triggers it

```tcl
package require tcltest
namespace import ::tcltest::*

test fail-1 {fails} -body {error no} -returnCodes eror -result no
```

## Fix

Write the name of the code, in upper or lower case, or its number:

```tcl
test fail-1 {fails} -body {error no} -returnCodes error -result no
```

## Where it does not fire

A value from a variable that is not constant, and a value with quoting inside
it, are not checked.

## How to suppress

Add `# noqa: W156` on the line **above** the test.

## Related

- [KCS codes index](README.md)
- [tcltest package support](../kcs-qa-tcltest-package-support.md)
- Related codes: `W154` (call refused).
