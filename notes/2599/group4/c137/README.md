# C137: renaming a class-object method onto the class's own `self method`

    oo::class create C {
        self method make {} { return self }
    }
    oo::objdefine C method build {} { return obj }
    puts [C make]
    puts [C build]

Rename at 0-based (3,23) (`build` in the objdefine declaration) to `make`:

    python3 <checkout>/.claude/skills/tcl-probe/tcl_probe.py lsp --json --require-fresh --new-name make rename w.tcl 3 23

Baseline rust d7c1f7b7 (/home/user/tcl-lsp/target/debug/tcl-lsp-server, mtime 18:50:02Z, stale false) and the
#2599 build (/home/user/wt-2599/target/debug/tcl-lsp-server, mtime 20:26:53Z) both return status OK with two edits,
(3,23) and (5,8). The result (renamed.tcl) redefines the `self method make`:

    tclsh8.6/9.0/9.1 w.tcl        -> self, obj
    tclsh8.6/9.0/9.1 renamed.tcl  -> obj, obj

`self method` in a class body and `oo::objdefine C method` share C's per-object method table, but the rename
collision check reads only `object_methods[key]`, not `ClassDef::class_methods`. Pre-existing; not part of #2599.
