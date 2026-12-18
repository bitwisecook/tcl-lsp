proc Make {} {eval [list set ::absent 1]}
Make
proc show {} {puts $::absent}
show
