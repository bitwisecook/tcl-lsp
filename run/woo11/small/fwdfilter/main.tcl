proc f x {return $x}
oo::class create C {forward m f
method g args {return g}
filter g}
puts [[C new] m 1 2]
