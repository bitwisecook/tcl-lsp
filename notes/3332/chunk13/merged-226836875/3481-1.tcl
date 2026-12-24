proc f args {return [llength $args]:$args}
puts [f [string trim a]\ y]
