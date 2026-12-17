proc p {y} {set r 0; switch -- $y {a - b {puts AB} default {set r D}}; puts done}
p a
p z
