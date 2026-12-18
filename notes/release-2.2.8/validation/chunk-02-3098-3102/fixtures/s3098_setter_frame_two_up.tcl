package require tcltest
proc Make {} {uplevel 2 {set absent 1}}
proc run {} {Make}
proc go {} {run; puts $absent}
go
