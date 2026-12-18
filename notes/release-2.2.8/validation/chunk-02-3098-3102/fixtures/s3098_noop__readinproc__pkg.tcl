package require tcltest
proc Make {} {}
Make
proc show {} {puts $::absent}
show
