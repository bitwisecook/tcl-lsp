# wret: which class does a call return

A procedure or method returns an `A` or a `B`, in 34 ways (`if` with and without `return`, `switch`, `try`, `return -level`, `eval`, `uplevel`, `apply`, `tailcall`, `upvar`, a bracket that returns). 11 more programs have a class with a `new` or `create` of its own (`self method`, `forward`, `oo::objdefine`, a metaclass, a mixin, `unknown`, `rename`). Every program runs without an error in tclsh 8.6.

- `python3 p.py BUILD`: every W308 is false. The aim is 0.
- `python3 r.py BUILD`: renames each method at its definition through the language server. The aim is `WRONG` 0: the program prints the same, or the rename is refused.

On 30 Dec: 7 (a0aff9a658) has 2 false W308 and 12 wrong renames, 8 (fa00335c30) has 32 and 108.
