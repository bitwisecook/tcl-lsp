proc f x {return $x}
oo::class create C {forward m f
constructor {} {oo::objdefine [self] method m args {return $args}}}
puts [[C new] m 1 2]
