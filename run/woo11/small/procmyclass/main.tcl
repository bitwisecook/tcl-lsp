proc ext {c d} {oo::define $c $d}
oo::class create C {method m {} {myclass c 1}}
ext C {self method c x {return $x}}
puts [[C new] m]
