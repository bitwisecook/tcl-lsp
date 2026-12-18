package require tcltest
proc Make {} {set cmd {set ::absent 1}; {*}$cmd}
proc run {} {Make; puts $absent}
run
