proc in_foreach {x} {foreach i $x {try {foo $i} on error {} {break}}}
proc in_for {} {for {set i 0} {$i < 3} {incr i} {try {foo $i} on continue {} {bar}}}
