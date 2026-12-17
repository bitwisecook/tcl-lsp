proc mark {n args} {set ::__cur $n; lappend ::__marks $n}
proc a {} {return 1} ;# D:d1
rename a b
proc a {} {return 2} ;# D:d2
mark 1 a; a
mark 2 b; b
