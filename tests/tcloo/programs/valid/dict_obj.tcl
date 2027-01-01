oo::class create C {method m {} {return 1}}
set d [dict create a [C new]]; puts [[dict get $d a] m]
