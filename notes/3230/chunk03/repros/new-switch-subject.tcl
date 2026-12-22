rename incr plus
proc p {} {set n 41; switch [plus n] {42 {puts yes} default {puts no}}; puts $n}
p
