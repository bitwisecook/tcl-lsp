proc mark {n args} {set ::__cur $n; lappend ::__marks $n}
proc a {} {return 1} ;# D:d1
proc mv {} {rename a b}
mv
mark 1 a; a
mark 2 b; b
