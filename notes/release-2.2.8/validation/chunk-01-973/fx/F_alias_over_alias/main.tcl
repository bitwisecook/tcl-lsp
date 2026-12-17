proc mark {n args} {set ::__cur $n; lappend ::__marks $n}
proc t {} {return 1} ;# D:d1
interp alias {} a {} t
interp alias {} b {} a
rename a {}
mark 1 a; a
mark 2 b; b
