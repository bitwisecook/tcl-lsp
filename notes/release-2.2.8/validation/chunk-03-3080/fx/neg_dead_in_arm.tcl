proc p {y} {switch -- $y {a - b {set t 1; set t 2; puts $t} default {set t 3; puts $t}}}
p a
p z
