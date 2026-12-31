oo::class create C {self method f x {return $x}}
source [file join [file dirname [info script]] inc.tcl]
puts [C f 1 2]
