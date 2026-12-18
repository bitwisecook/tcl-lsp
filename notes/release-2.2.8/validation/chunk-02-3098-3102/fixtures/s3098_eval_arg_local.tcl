package require tcltest
proc Run {args} {eval $args}
Run set absent 1
puts $absent
