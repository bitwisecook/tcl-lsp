oo::class create C {self method f x {return $x}}
foreach k {C} {oo::objdefine $k method f args {return $args}}
puts [C f 1 2]
