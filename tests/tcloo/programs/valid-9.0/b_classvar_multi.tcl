oo::class create C {initialise {variable a 1 b 2}; method m {} {classvariable a b; return $a$b}}
puts [[C new] m]
