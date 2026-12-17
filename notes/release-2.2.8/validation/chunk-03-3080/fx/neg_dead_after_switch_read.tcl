proc p {y} {set r 0; switch -- $y {a - b {puts AB} default {puts D}}; set r 2; puts done}
p a
