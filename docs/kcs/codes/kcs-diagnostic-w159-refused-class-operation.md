# KCS: W159 — Class operation that Tcl always refuses

> **Audience:** User
> **Type:** Diagnostic

## Applies to

all-editors, diagnostic, command-walk

## Profiles

default

## Question

Why is this `oo::` command marked, when nothing in it is misspelt?

## Why

Some TclOO commands fail on every run because of what the script did before
them, or because of the words they contain. Tcl reports the error only when the
command runs, which for a method body can be much later. W159 gives the error
that tclsh would give.

It covers these operations:

| Operation | Example |
| --- | --- |
| Create an object or class under a name in use | `C create x` twice |
| Configure something that is not a class or an object | `oo::define $name` for a plain object, `oo::copy` of a procedure |
| Relate classes in a way that cannot work | a class that is its own superclass or mixin, a superclass cycle, the same superclass twice, a superclass that is an object |
| Use an unknown slot operation | `mixin -bogus A` |
| Declare a variable name that cannot be one | `variable a::b`, `variable a(b)` |
| Declare a property wrongly (Tcl 9.0) | an unknown kind or option, a name with `::` |
| Ask `info class` or `info object` for an operation that does not exist, or about something that is not a class | `info class methdos C` |
| Call an object after it was destroyed | `$o destroy; $o m` |
| Create an instance of an `oo::abstract` class, or a named one of an `oo::singleton` class | `One create x` |
| Call `next` or `nextto` with nothing left to call | `method m {} {next}` in a class without a parent |
| Read a class variable or property that nothing sets (Tcl 9.0) | `classvariable n; puts $n` |

A wrong argument count for a method, a class method or a `forward` is reported
as E002 or E003. A call of a method that does not exist, also through
`callback`, `link` or `myclass`, is reported as W308.

## Symptoms

- A warning on the word that Tcl refuses: "Tcl always refuses this: can't
  create object "x": command already exists with that name"

## Example that triggers it

```tcl
oo::class create Shape {
    method area {} { next }
}
Shape create s
Shape create s
```

`next` has no further `area` to call, and the second `create` finds the name
`s` in use.

## Fix

- Destroy or rename the first object before you use its name again, or let
  `Shape new` pick a name.
- Remove the `next`, or give the class a `superclass` that has the method.
- For the other operations, correct the word that the message names.

## When it stays silent

The check follows the commands of a script from the top. When it reaches a
command that could create, rename or destroy commands in a way it cannot
follow, such as `source` or a call of a procedure, it forgets what it knew. It
judges `next` only in a class that the document makes objects of and that no
other class of the document inherits from or mixes in, because elsewhere the
class of the object decides what comes next. A `next` behind an `if` is not
judged. iRules have no TclOO, so W159 does not run there.

## How to suppress

Use `# tcl-lsp: disable=W159`, or disable W159 in editor diagnostic settings.

## Related

- [KCS codes index](README.md)
- [command walk](../../GLOSSARY.md#command-walk)
- [Execution evidence: class operations Tcl refuses](../../../evidence/tcl/tcloo-refused-operations.md)
- [Diagnostics feature](../features/kcs-feature-diagnostics.md)
