oo::class create C {method up {s} {uplevel 1 $s}; method m {} {set x 1; my up {set x 2}; return $x}}
puts [[C new] m]
