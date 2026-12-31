oo::class create C {method n x {return $x}
constructor {} {oo::objdefine [self] method n args {return $args}}}
puts [[C new] n 1 2]
