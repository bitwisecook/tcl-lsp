proc p {l} {set r 0; foreach e $l {switch -- $e {a - b {set r AB} default {append r $e}}}; puts $r}
p {a b c}
p {c d}
p {c a}
