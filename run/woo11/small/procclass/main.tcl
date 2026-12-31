proc ext {c d} {oo::define $c $d}
oo::class create C {self method f x {return $x}}
ext C {self method f args {return $args}}
puts [C f 1 2]
