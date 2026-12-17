proc mark {n args} {set ::__cur $n; lappend ::__marks $n}
proc h {} {return 1} ;# D:d1
mark 1 h; h
rename h h_moved
mark 2 h_moved; h_moved
mark 3 h; h
proc h {} {return 1} ;# D:d2
mark 4 h; h
