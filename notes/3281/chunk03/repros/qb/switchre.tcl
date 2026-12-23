proc p {} {set n abc; switch -regexp -matchvar n -- $n {b {puts $n}}; puts $n}
puts [catch p r]$r
