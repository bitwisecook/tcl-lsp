oo::class create W {method n args {return $args}}
oo::class create C {method n x {return $x}
constructor {} {oo::objdefine [self] mixin W}}
puts [[C new] n 1 2]
