_Requested by **James** · [project thread](https://claude.ai/code/project/chan_014PBFDHXGQL8dMkty8iLdov?thread=cmsg_014PBFDHXGQL8dMkty8iLdovEkT1eyFw5Hj6CKzJhDnUMb)_

## Summary

Pull request 11 of the 2.2.8 plan, the last one before the freeze: what the replays of the TclOO issues on the merged code still found.

**W308 (#3619)**
- No false W308 where a procedure is defined again: under a computed name (`proc $name {} {B new}`), by a file that the document runs, or by another file of the same program. E002 and E003 for its methods go too.

**Rename (#3617)**
- Seven more renames that change what a TclOO program does are refused, and the refusal names the file and the line.
- A file that computes a class (`oo::define $cls …`, `info object isa typeof $o $cls`) is read before a rename, also when it never writes the class's name.
- Fewer renames are refused without need: a value that only another stack frame or an unrelated text holds is not taken for the renamed name.

**Editor help (#3618)**
- Go to definition works on `C new` and `C create` (the constructor), `renamemethod old`, `$o configure -size` and `classvariable x`.
- Hover on `$o destroy`, `my varname`, `my eval` and `self object` shows Tcl's text; `classvariable`, `link` and `mymethod` show the command of Tcl 9.
- `info object isa ` completes its categories.

**Checks (#3619)**
- W315 for a slot operation that the release doesn't have (`mixin -bogus C`). W308 for `create` on an `oo::singleton` class, and an unknown method in `callback`, `mymethod`, `link` and `myclass`.
- W001 for a misspelt operation of `info class` and `info object`.
- New code W161: `info class`, `info object` or `oo::copy` on something that is no class or object.
- E002 and E003 for class methods, for `[Class new] m` and for `forward m string length`.
- Three forms stay silent (#3752): an undefined `classvariable`, a method after `$o destroy`, and reading a property that was never set.

**W210 (Refs #3729)**
- A caught script at global scope that unsets, loops or leaves before the write gives its W210 again. The third form stays as a limit in #3743.

**Accepted limits**
- W308 can still be false where a neighbour that only a third file runs defines the procedure under a computed name, and where a procedure with an explicit `return` is defined twice, as in v2.2.7.
- A rename does not change names in printed text or built while the program runs (`obj[incr n]`).
- Go to definition finds nothing on `deletemethod old`, nor on `renamemethod old new` in another file's `oo::define`.
- 125 of 292 TclOO renames in Tcllib are refused, 131 before (#3731).

Refs #3617, #3618, #3619, #3729, #3731.

## Validation

- TODO

🤖 Generated with [Claude Code](https://claude.com/claude-code)

https://claude.ai/code/session_017u5g3Mbiwybb5vP5vATwcd
