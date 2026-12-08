set x 1
puts [list $x [expr {010}] [catch {string insert abc 1 X}]]
