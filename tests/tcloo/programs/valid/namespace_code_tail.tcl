oo::class create C {method m {} {tailcall my n 1}; method n {x} {return $x}}
puts [[C new] m]
