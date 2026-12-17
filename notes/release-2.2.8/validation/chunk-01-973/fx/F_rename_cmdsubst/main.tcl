proc mark {n args} {set ::__cur $n; lappend ::__marks $n}
proc a {} {return 1} ;# D:d1
set x [rename a b]
mark 1 a; a
mark 2 b; b
