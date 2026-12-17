set c 1
set x [expr {$c*2}]
if {$c} { catch {set x 77}; puts "x=$x" } else { puts none }
