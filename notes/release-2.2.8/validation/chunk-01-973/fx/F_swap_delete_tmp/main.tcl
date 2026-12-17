proc mark {n args} {set ::__cur $n; lappend ::__marks $n}
proc a {} {return 1} ;# D:d1
rename a tmp
mark 1 a; a
mark 2 tmp; tmp
rename tmp {}
mark 3 tmp; tmp
