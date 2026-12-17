# min 8.5
proc p {y} {set r 0; switch -regexp -nocase -- $y {^a - ^b {set r AB} default {puts [info exists r]}}; puts $r}
p A
p Z
