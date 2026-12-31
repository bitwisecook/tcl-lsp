cd [file dirname [info script]]
oo::class create C {self method f x {return $x}}
source inc.tcl
puts [C f 1 2]
