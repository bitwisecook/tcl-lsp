proc mark {n args} {set ::__cur $n; lappend ::__marks $n}
proc ::h {} {return 1} ;# D:d1
rename ::h ::h2
mark 1 ::h; ::h
mark 2 ::h2; ::h2
mark 3 h; h
