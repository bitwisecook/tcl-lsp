# wret: which class does a call return

A procedure or method returns an `A` or a `B`, in 34 ways (`if` with and without `return`, `switch`, `try`, `return -level`, `eval`, `uplevel`, `apply`, `tailcall`, `upvar`, a bracket that returns). 11 more programs have a class with a `new` or `create` of its own (`self method`, `forward`, `oo::objdefine`, a metaclass, a mixin, `unknown`, `rename`). Every program runs without an error in tclsh 8.6.

- `python3 p.py BUILD`: every W308 is false. The aim is 0.
- `python3 r.py BUILD`: renames each method at its definition through the language server. The aim is `WRONG` 0: the program prints the same, or the rename is refused.

On 30 Dec: 7 (a0aff9a658) has 2 false W308 and 12 wrong renames, 8 (fa00335c30) has 32 and 108.

`progs2.py` holds 99 more programs: a local that a helper, a bracket, a trace, `dict with` or `apply` replaces, and procedures and classes that are redefined. Run them with `two.py`: `python3 two.py p.py BUILD` counts false W308, `python3 two.py r.py BUILD` renames. Three programs do not run and are left out of the W308 count. Pull request 7 gives 4 and 15; the aim is 0 and 0 for what 7 has right.

`progs3.py` holds 246 programs: a procedure that seems to return an `A` and returns a `B` (three forms), and 82 ways for the result to reach the call `m`. `python3 three.py r.py BUILD` renames the method in both classes. No rename may be wrong; refusing is right.

`progs4.py` holds 574 programs: the same 82 ways, but the returned `B` answers through a `forward`, `unknown`, a mixin, a superclass, `oo::objdefine`, a later `oo::define` or `renamemethod`. `python3 four.py r.py BUILD` renames `m` in `A`; no rename may be wrong.
