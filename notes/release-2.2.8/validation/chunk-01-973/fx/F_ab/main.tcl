proc mark {n args} {set ::__cur $n; lappend ::__marks $n}
proc a {} {return 1} ;# D:d1
mark 1 a; a
rename a b
mark 2 b; b
mark 3 a; a
