proc ext {c d} {oo::define $c $d}
oo::singleton create S {}
ext S {self method create n {return $n}}
puts [S create x]
