# min 8.5
proc p {y} {set m keep; switch -regexp -matchvar m -- $y {^(q) {set r 1} default {append m !}}; puts $m}
p q
p z
