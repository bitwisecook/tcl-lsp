oo::class create C {method n x {return $x}
method g args {return g}
filter g}
puts [[C new] n 1 2]
