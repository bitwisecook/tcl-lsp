proc mark {n args} {set ::__cur $n; lappend ::__marks $n}
proc t {} {return 1} ;# D:d1
interp alias {} a {} t
rename a b
interp alias {} a {} t
mark 1 a; a
mark 2 b; b
