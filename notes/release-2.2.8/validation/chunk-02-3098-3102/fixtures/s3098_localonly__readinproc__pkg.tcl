package require tcltest
proc Make {} {set absent 1}
Make
proc show {} {puts $::absent}
show
