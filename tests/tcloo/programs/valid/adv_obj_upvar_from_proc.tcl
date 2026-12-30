oo::class create C {method up {v} {upvar 1 $v q; set q 2}}
proc p {} {set c [C new]; set x 1; $c up x; return $x}; puts [p]
