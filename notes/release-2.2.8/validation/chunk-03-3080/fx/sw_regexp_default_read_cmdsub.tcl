proc p {y} {set r 0; switch -regexp -- $y {^a - ^b {set r AB} default {puts "got [set r]"}}; puts $r}
p a1
p b1
p c1
p zz
