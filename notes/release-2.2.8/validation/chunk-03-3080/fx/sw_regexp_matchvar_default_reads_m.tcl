# min 8.5
proc p {y} {set m old; switch -regexp -matchvar m -- $y {^a(b) {set m X} default {lappend m d}}; puts $m}
p ab
p z
