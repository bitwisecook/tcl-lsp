proc ei {script} { catch {uplevel 1 $script} m; return $::errorInfo }
proc b1 {} { puts [expr {1/0}] }
proc b2 {} { set y [expr {1/0}] }
puts [list [ei b1] [ei b2]]
