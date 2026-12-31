proc f x {}
oo::class create C {forward m f
constructor {} {proc f args {return $args}}}
puts [[C new] m 1 2]
