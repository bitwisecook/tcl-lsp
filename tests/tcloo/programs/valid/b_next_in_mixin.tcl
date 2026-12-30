oo::class create Log {method m args {return "L[next {*}$args]"}}
oo::class create C {mixin Log; method m {a b} {return $a$b}}
puts [[C new] m 1 2]
