package require tcltest
oo::class create Make {method m {} {uplevel 1 {set absent 1}}}
proc run {} {set o [Make new]; $o m; puts $absent}
run
