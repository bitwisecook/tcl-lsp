foreach i {1 2 3} {set t [clock microseconds]; catch {string length}; puts [expr {[clock microseconds]-$t}]}
