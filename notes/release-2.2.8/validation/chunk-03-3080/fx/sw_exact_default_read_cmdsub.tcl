proc p {y} {set r 0; switch -exact -- $y {a - b {set r AB} default {puts "got [set r]"}}; puts $r}
p a
p b
p c
p zz
