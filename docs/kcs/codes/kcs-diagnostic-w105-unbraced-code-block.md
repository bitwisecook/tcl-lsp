# KCS: W105 — Why must code blocks be braced?

> **Audience:** User
> **Type:** Diagnostic

## Applies to

all-editors, diagnostic, lexing

## Profiles

default

## Question

Why does the analyser warn about an unbraced script argument to `eval`,
`uplevel`, `if`, `while`, `proc`, `foreach`, `catch`, or another command that
runs a script?

## Why

An unbraced script argument is substituted before the command sees it, so the
text that runs is not the text you wrote. It also cannot be byte-compiled.

The finding is an Error when the block provably contains a substitution
(`$var` or `[cmd]`), because the block is then evaluated twice and the second
pass can run attacker-controlled text. Without a substitution it is style-only
and stays a Warning.

The check applies wherever the command is written, including inside a `[...]`
command substitution: `set s [eval "puts $x"]` is flagged like `eval "puts $x"`.
It covers every script argument the command spec declares, whichever part of the
analyser walks that body: `proc p {} "puts $x"`, `namespace eval ns "…"`,
`foreach i $l "…"`, `switch $x a "…"` and `catch "…"` are flagged like `eval`.
For `proc` the quoted body is substituted once, when the procedure is defined,
and the result is the code that runs on every call; to build a body from values
on purpose, use `[list …]` or a variable.

## Symptoms

- A squiggle under the script argument — red when the block substitutes,
  yellow when it does not.
- The message names the command: "Code block argument to 'uplevel' should be
  braced for clarity and to prevent accidental substitution. Use braces:
  { … }", or, for the Error case, "Code block argument to 'eval' is not braced
  and contains substitutions — risk of double substitution. Use braces:
  { … }".
- A **Wrap code block in braces** quick fix on the diagnostic, where bracing
  keeps the meaning (see below).

## Example that triggers it

```tcl
proc reset_counter {} {
    uplevel 1 "set count 0"
}
```

The analyser reports **`W105`** on the quoted body.

## Fix

```tcl
proc reset_counter {} {
    uplevel 1 {set count 0}
}
```

A bare variable holding a script (`eval $cmd`) and a whole-word command
substitution (`eval [list set y $x]`) are not flagged: bracing either would
turn the reference into literal text. Where the command spec declares that a
script may begin with `+` to append (Tk `bind tag sequence +[list …]`,
`canvas bind`, `text tag bind`), `+` followed by one command substitution is
treated the same way. Anywhere else the `+` is ordinary script text:
`eval +[build]` substitutes the built script a second time and is flagged.

The quick fix is offered only where the braced body still reads the same
variables: a body that runs at once in the frame it is written in (`eval`,
`if`, `catch`, `foreach`, …), or one with no substitution at all. A
substituting body that runs in another frame or later — `proc`, `namespace
eval`, `uplevel`, `after`, `bind` — is reported without the fix, because once
braced its `$var` would be read in that other frame (`uplevel 1 "set n $n"`
would read the caller's `n`, not this one's).

Nor is it offered where the script needs that first substitution:
`eval "$c"` runs the script in `c`, while `eval {$c}` calls a command of that
name, and `eval "puts {$x}"` prints the value, while `eval {puts {$x}}` prints
`$x`. The same goes for a list whose words the script takes apart:
`eval "puts [list $x]"` and `eval "cmd $args"`. Write `puts $x` and
`cmd {*}$args` there.

## How to suppress

Add `# noqa: W105` on the line **above** the offending command.

## Related

- [KCS codes index](README.md)
- [Diagnostics feature](../features/kcs-feature-diagnostics.md)
- [lexing](../../GLOSSARY.md#lexing)
- Related codes: `W100`, `W101`, `W106`
