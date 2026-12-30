# KCS: W103 — Does open with a pipeline prefix execute shell commands?

> **Audience:** User
> **Type:** Diagnostic

## Applies to

all-editors, diagnostic, command-walk

## Profiles

default

## Question

Why does the analyser warn when `open` is called with a `|` pipeline prefix?

## Why

A pipe prefix in the path executes shell commands under attacker control, enabling arbitrary command execution on the host.

## Symptoms

- A yellow squiggle under the first argument of the `open` call, with the
  message "open with a pipeline containing variable/command substitution risks
  command injection. Validate and sanitize the command before passing to
  open."
- For a literal pipeline the severity drops to a hint: "open with a pipeline
  ("|") executes an external command. Ensure the command is not influenced by
  untrusted input."
- For a dynamic first argument with no literal `|`: "open with a dynamic
  argument (variable or command substitution): if the value starts with "|",
  it will execute a command pipeline. Validate input or use explicit I/O
  commands."

## Example that triggers it

```tcl
set cmd [gets stdin]
open "|$cmd"
```

The analyser reports **`W103`** on the `|$cmd` argument token.

## Fix

```tcl
set fd [open $validated_path r]
```

Validate that the path does not begin with `|` before passing it to `open`.
For Tcl 8.5 and later the analyser recognises a path from `file normalize`
and a join with that base and literal filename components. On Tcl 8.4 it
keeps the warning because tilde expansion can use an environment-dependent
home directory. It also accepts a variable that the command just before
`open` sets to a literal path. Normalising a path does not confine it to a directory.

## How to suppress

Add `# noqa: W103` on the line **above** the offending command.

## Related

- [KCS codes index](README.md)
- [Diagnostics feature](../features/kcs-feature-diagnostics.md)
- [command walk](../../GLOSSARY.md#command-walk)
- Related codes: `W300`, `W313`
