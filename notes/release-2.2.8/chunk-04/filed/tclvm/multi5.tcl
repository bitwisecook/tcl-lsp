proc f args {return [llength $args]:$args}
puts [f 1 [string range abc 0 end]\ y]
