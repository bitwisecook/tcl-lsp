package require tcltest
proc Run {script} {uplevel 1 $script}
proc go {} {Run {set absent 1}; puts $absent}
go
