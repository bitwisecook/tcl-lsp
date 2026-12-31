oo::class create C {constructor {a b} {}; method m {x} {return $x}}
set o [C new 1]
C create p 1 2 3
puts [C new 1]
proc f {} {C new 1}
