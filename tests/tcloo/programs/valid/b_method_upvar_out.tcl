oo::class create C {method get {vn} {upvar 1 $vn v; set v 3; return 1}}
set c [C new]
if {[$c get val]} {puts $val}
proc p {c} {if {[$c get val]} {return $val}}
puts [p $c]
