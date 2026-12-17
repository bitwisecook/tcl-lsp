# min 8.6
proc p {y} {set r 0; try {switch -- $y {a - b {set r AB} default {incr r 3; error E}}} on error {} {puts caught}; puts $r}
p a
p z
