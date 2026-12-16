proc run {} {puts [format %s%s [proc ::expr args {return hijack}] [expr {1+1}]]}
run
