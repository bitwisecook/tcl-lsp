oo::class create A {method hi {} {return A}}
oo::class create B {method lo {} {return B}}
set o [A new]
oo::objdefine $o class B
puts [$o lo]
