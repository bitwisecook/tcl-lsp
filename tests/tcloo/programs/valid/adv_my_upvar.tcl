oo::class create C {method up {v} {upvar 1 $v q; set q 2}; method m {} {set x 1; my up x; return $x}; method rd {v} {upvar 1 $v q; puts $q}; method k {} {set x 1; my rd x; set x 2; my rd x}}
set c [C new]; puts [$c m]; $c k
