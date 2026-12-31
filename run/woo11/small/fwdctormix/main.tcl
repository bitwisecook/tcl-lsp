proc f x {return $x}
oo::class create W {method m args {return $args}}
oo::class create C {forward m f
constructor {} {oo::objdefine [self] mixin W}}
puts [[C new] m 1 2]
