# KCS: Why does the editor refuse to rename a symbol?

> **Audience:** User
> **Type:** Q&A

## Applies to

all-editors

## Question

Why does the editor refuse to rename a symbol, although it finds the symbol?

## Answer

Because the program would do something else after the rename. The server looks
at every changed file once more before it sends the changes. When a place still
needs the old name, it changes nothing and names that place, with its file and
line.

| Refused because | Example |
|---|---|
| The old name stands in text that the program runs. | `eval "work a"` |
| The old name stands in text, and the program takes names from values. | `set n total`, then `puts [set $n]` |
| A procedure uses a variable of its caller by its name. | `proc inc n {upvar 1 $n x; incr x}`, then `inc total` |
| The program compares the old name with names that it looks up. | `if {[lindex [info level 0] 0] eq "work"}` |
| A pattern finds only one of the two names. | `info vars ::box::c*` |
| The name stands for two commands in turn, and one body can call both. | `rename work old`, then a second `proc work`, with `proc main {} {work}` run before and after |
| The new name already belongs to something else. | a second parameter with that name |

Comments, and text that is only printed or logged, keep the old name and do not stop the
rename.

The server cannot always tell which text reaches such a place, so it can refuse
a rename that would be safe. Change the place that the message names by hand,
or give the text another form, and rename again.

In a very large folder the name can stand in too many files to check them all.
The server then refuses the rename after two minutes at most, or earlier when
the check would need too much memory. The message says so. Open only the folder
that the name belongs to and rename it there.

One case is not found: a name that is put together while the program runs, such
as `"wo$x"`. Search for a part of the old name after a rename in such a
program.

## Related

- [KCS index](README.md)
- [Glossary](../GLOSSARY.md)
- [Does the language server follow `rename` and `interp alias`?](kcs-qa-does-the-server-follow-rename-and-interp-alias.md)
