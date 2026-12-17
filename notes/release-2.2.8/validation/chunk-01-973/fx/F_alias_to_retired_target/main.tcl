proc mark {n args} {set ::__cur $n; lappend ::__marks $n}
proc t {} {return 1} ;# D:d1
interp alias {} a {} t
mark 1 a; a
rename t {}
mark 2 a; a
mark 3 t; t
