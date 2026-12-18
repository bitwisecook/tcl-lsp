package require tcltest
proc Make {} {set c set; $c ::absent 1}
Make
proc show {} {puts $::absent}
show
