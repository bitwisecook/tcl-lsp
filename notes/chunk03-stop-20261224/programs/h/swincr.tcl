proc p {c} {set x [expr {$c*2}]; if {$c} {switch -- [incr x] {3 {puts "x=$x"} default {puts "d=$x"}}} else {puts none}}
p 1
p 0
p 3
