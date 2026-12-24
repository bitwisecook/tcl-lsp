# KCS: Does the language server follow `rename` and `interp alias`?

> **Audience:** User
> **Type:** Q&A

## Applies to

all-editors, tcl-lsp-cli

## Answer

Yes, for the bindings a file is certain to run.

Tcl resolves a command by its interpreter-level *binding*, not by the spelling
used to invoke it. After

```tcl
interp alias {} myfmt {} format
```

`myfmt` **is** `format`, and after

```tcl
rename format origfmt
```

`origfmt` is `format` while `format` no longer exists at all. The server reads
those statements and applies the real command's grammar to the name that now
carries it, and withholds it from the name that no longer does.

Four kinds of statement are followed:

| Statement | Effect |
|---|---|
| `namespace import ::tcltest::*` | `test` is `::tcltest::test` |
| `interp alias {} myfmt {} format` | `myfmt` is `format` |
| `rename format origfmt` | `origfmt` is `format`; `format` is gone |
| `proc format {args} {…}` | `format` is your procedure, not the built-in |

Chains compose: after `interp alias {} a {} format` and then `rename a b`, `b`
is `format`.

The explicitly global spelling behaves identically to the bare one, so
`::myfmt` and `myfmt` are the same command.

### What changes as a result

Everything that reads a command's grammar follows the binding: syntax
highlighting, format-specifier hints, code folding, **formatting**, minifying,
go-to-declaration, the call graph, parameter-usage inference, and — for
iRules — which arguments name BIG-IP objects.

Formatting is the most visible:

```tcl
rename if maybe
maybe {$x} {puts a}
```

The `maybe` call is left exactly as written — its argument is no longer the
server's business — while a call to `if` through a proven alias is expanded
onto its own lines exactly as `if` would be.

### What the server will not guess

It abstains — leaves the name alone, or applies no grammar at all — rather
than guessing, whenever it cannot prove the binding:

- a **computed** binding (`rename $old new`, `interp alias {} $n {} eval`);
- an alias with **pre-bound arguments** (`interp alias {} pad {} format %08x`),
  which shifts every argument position;
- a binding in **another interpreter** (`interp alias slave …`), or a command
  hidden in a safe one;
- a binding in a body that **may not run**, such as an `if` on a variable. The
  commands in that body see it. After the body, no grammar applies to a name it
  changed, unless the change was a guarded `proc` for a command your Tcl
  release has (`if {[info commands lassign] eq ""} {proc lassign …}`): that is
  taken for a stand-in, and the name keeps the command's grammar;
- anything reached through `unknown`, a trace, or a computed command name.

It also abstains when a file binds the same name twice and the reader has no
byte position to choose between them, which is the case for the formatter and
the minifier's body rewriting.

### Order, bodies and procedures

Bindings are read in the order the file runs them, so a call written before a
`rename` still sees the original command.

- A `namespace eval` block binds names for that namespace only. A command there
  is looked up in the namespace, then along its `namespace path`, then globally.
- `catch`, `try` and `eval` bodies are followed, and so are an `if` or a loop
  whose condition is constant.
- What a procedure imports, renames or deletes takes effect where the
  procedure is called.
- A command inside a procedure sees the bindings in force at the first call of
  that procedure, or at the end of the file when no call is visible.

## Related

- [Command registry design doc](../design/compiler/command-registry.md#known-limitations)
  — the descriptor, the positioned/unpositioned split, and the per-consumer table.
- [Name resolution](../design/analysis/name-resolution.md)
  — the import/alias/rename link graph and its follow-versus-rewrite policy.
