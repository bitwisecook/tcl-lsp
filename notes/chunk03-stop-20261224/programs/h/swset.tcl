proc p {c} {set x [expr {$c*2}]; if {$c} {switch -- [set x 9] {9 {puts "x=$x"} default {puts "d=$x"}}} else {puts none}}
p 1
p 0
p 3
