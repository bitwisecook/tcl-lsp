# TclVM info frame support

Pinned Tcl 8.5.19, 8.6.18, 9.0.5 and 9.1.0 accept `info frame 0` in the plain fixture. TclVM advertises the word in its option table but dispatches it to an unknown-subcommand error. Verify no-argument, relative and absolute levels, command origin, source/compiled procedure, eval/uplevel and coroutine cuts through the existing frame metadata. Reuse the shared registry feature boundary and standalone frame contracts. The fixture observes file arguments and a stdin source entry.
