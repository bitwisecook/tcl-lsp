oo::class create C {forward m package vsatisfies}
set o [C new]
puts [$o m 9.0 8.6 9.0-]
