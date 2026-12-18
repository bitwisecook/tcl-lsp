package require tcltest
proc Inner {} {uplevel 2 {set absent 1}}
proc Make {} {Inner}
proc go {} {Make; puts $absent}
go
