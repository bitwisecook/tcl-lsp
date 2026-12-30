oo::class create C {method m {} {return [lmap x {1 2} {my dbl $x}]}; method dbl {x} {expr {$x*2}}; method ap {} {apply {{o x} {$o dbl $x}} [self] 4}}
set c [C new]; puts [$c m][$c ap]
