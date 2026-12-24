proc f args {puts [llength $args]:$args}
set x [f 1 [string range abc 0 end]\ y]
