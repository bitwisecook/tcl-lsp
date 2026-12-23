proc p {c} {set x $c; if {$c} {switch -- [incr c] {2 {puts "x=$x"} default {puts "d=$x"}}}}
p 1
p 0
p 3
