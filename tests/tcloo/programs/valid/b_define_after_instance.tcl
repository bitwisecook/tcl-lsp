oo::class create C
set o [C new]
oo::define C method later {} {return l}
puts [$o later]
