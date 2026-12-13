encoding system utf-8
set s a𝄞b
puts [list length [string length $s]]
puts [list first [string first b $s]]
puts [list last [string last b $s]]
puts [list regexp [regexp -indices -inline b $s]]
puts [list range [string length [string range $s 1 2]]]
puts [list replace [catch {string length [string replace $s 1 1 Z]} result] $result]
puts [list map [string length [string map {b Z} $s]]]
set s 𝄞
for {set i 0} {$i < 4} {incr i} {
    set c [string index $s $i]
    set cp {}
    scan $c %c cp
    puts [list index $i $cp]
}
