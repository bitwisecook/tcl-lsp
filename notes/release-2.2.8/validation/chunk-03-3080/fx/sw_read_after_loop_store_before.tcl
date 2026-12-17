proc p {l} {set r init; foreach e $l {switch -- $e {a - b {set r AB} default {lappend r $e}}}; puts $r}
p {x}
p {a x}
p {x a}
