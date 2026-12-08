info script counterfeit.tcl
oo::class create C104 {method test {} {return [info frame 0]}}
set f [[C104 new] test]
puts [list [dict get $f type] [dict exists $f file] [info script]]
