set hex_clean ff1176
set n 5
scan [string range $hex_clean 0 1] %x r
scan [string range $hex_clean 2 3] %x g
scan [string range $hex_clean 4 5] %x b
puts "$r $g $b [expr $n + 1]"
