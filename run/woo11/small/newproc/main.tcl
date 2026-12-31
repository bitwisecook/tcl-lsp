proc ext {c d} {oo::define $c $d}
oo::class create C {method n x {return $x}}
ext C {method n args {return $args}}
puts [[C new] n 1 2]
