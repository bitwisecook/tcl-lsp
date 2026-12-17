proc mark {n args} {set ::__cur $n; lappend ::__marks $n}
proc a {} {rename a b; return 1} ;# D:d1
mark 1 a; a
mark 2 a; a
mark 3 b; b
