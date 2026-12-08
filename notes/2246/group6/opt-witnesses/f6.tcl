set x 5
puts [expr {$x + 1}]
catch {set y 2} x
puts [expr {$x + 1}]
