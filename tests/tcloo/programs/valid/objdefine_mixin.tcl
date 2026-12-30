oo::class create A {method hi {} {return A}}
oo::class create M {method hi {} {return M[next]}; method extra {} {return x}}
set o [A new]
oo::objdefine $o mixin M
puts [$o hi][$o extra]
