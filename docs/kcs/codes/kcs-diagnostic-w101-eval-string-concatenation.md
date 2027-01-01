# KCS: W101 — Does eval with string concatenation allow code injection?

> **Audience:** User
> **Type:** Diagnostic

## Applies to

all-editors, diagnostic, command-walk

## Profiles

default

## Question

Why does the analyser warn when `eval` is called with a concatenated string?

## Why

An attacker who controls any part of the concatenated string can inject arbitrary Tcl commands.

## Symptoms

- A yellow squiggle appears under the `eval` call, with the message "eval with
  substituted arguments risks code injection. Prefer direct invocation or
  {*}$cmdList to preserve argument boundaries."

## Example that triggers it

```tcl
set cmd "puts"
eval "$cmd $userInput"
```

The analyser reports **`W101`** on the `eval` call.

## Fix

```tcl
eval [list puts $userInput]
```

Use `list` to construct the command safely, preventing substitution of metacharacters.

The quick fix that writes `eval [list …]` is offered for one command with a
literal name whose words `list` can take as they are. It isn't offered where a
word is a list already, as in `eval "cmd $args"`: write `cmd {*}$args` there.

## How to suppress

Add `# noqa: W101` on the line **above** the offending command.

## Related

- [KCS codes index](README.md)
- [Diagnostics feature](../features/kcs-feature-diagnostics.md)
- [command walk](../../GLOSSARY.md#command-walk)
- Related codes: `W102`, `W301`
