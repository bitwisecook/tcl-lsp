oo::class create B {method m {} {return 1}; method m {x} {return $x}}
[B new] m
