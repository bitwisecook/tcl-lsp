package require tcltest
proc Make {} {set cmd {set ::absent 1}; {*}$cmd}
Make
Make
puts $absent
