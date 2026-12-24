# A list whose first element starts with #, which 8.4 leaves bare.
lappend l #a; puts $l
puts [list #a #b]; puts [list a #b]; puts [list # x]; puts [list "#a b"]; puts [list "#\{"]
puts [lindex [list [list #a]] 0]; puts [linsert {b c} 0 #a]; puts [lreplace {b c} 0 0 #a]
puts [concat #a b]; puts [split #a,b ,]; puts [lrange {#a b} 0 1]; puts [lsort {#b #a}]
array set z {#k v}; puts [array get z]; puts [list {#a$b}]; puts [list "#a\\"]
puts [llength [list #a b]]; foreach x [list #a b] {puts <$x>}
puts [list [list #a b] c]; set d {}; lappend d {}; puts $d; puts [list "#a\nb"]
proc p {args} {return $args}; puts [p #x y]
