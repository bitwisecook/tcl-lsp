set hex_clean ff1176
set n 5
set r [expr 0x[string range $hex_clean 0 1]]
set g [expr 0x[string range $hex_clean 2 3]]
set b [expr 0x[string range $hex_clean 4 5]]
puts "$r $g $b [expr $n + 1]"
