proc p {y} {set r 0; switch -- [set r $y] {a - b {puts AB} default {puts D}}; puts done}
p a
p z
