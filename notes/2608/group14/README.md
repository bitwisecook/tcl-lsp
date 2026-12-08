# #2608 / C7 — group 14

Owner: group 14 agent. Fresh debug `tcl` built from rust 79857da2 (+ #2584 lens-only change).

## Oracle (cases.tcl; tclsh 9.0.5 and 9.1.0 identical)

```
Same: 1 bad property "-zz": must be -size      ;# configurable class with its own configure
Sub: 1 bad property "-zz": must be -size       ;# configurable subclass of a configurable base, own configure
Plain: 1 bad property "-zz": must be -size     ;# plain oo::class subclass of a configurable base, own configure
Mixed: 0 mixin                                 ;# configure supplied by `mixin M`
Replaced: 0 own                                ;# `mixin N` replaces the support mixin; own configure runs
Cleared: 0 own                                 ;# `oo::define T { mixin -clear }`; own configure runs
```

`info object call` lists `::oo::configuresupport::configurable` (the support mixin the definer installs) ahead
of every class's own `configure`, including a plain subclass's. A mixin slot write can replace or remove it.

## Analyser today (`tcl diag --dialect tcl9.0 --code W127`, cases/*.tcl, 1-based)

exact: W127 at 7:14. same, sub, plain: none (RUNTIME_ERROR_NO_DIAG). mixed, replaced, cleared: none (correct).
The checker abstains whenever `ClassHierarchy::method_target(class, "configure")` finds any user method.
