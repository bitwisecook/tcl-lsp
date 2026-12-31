proc f x {return $x}
oo::class create C {forward m f
method g args {return g}
filter g}
set o [C new]
puts [$o m 1 2]
