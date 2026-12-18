package require tcltest
proc Make {} {upvar 1 absent a; set a 1}
Make
proc show {} {puts $::absent}
show
