package require tcltest
proc Run {args} {eval $args}
proc go {} {Run set absent 1; puts $absent}
go
