proc mark {n args} {set ::__cur $n; lappend ::__marks $n}
proc h {} {return 1} ;# D:d1
rename h {}
proc h {} {return 2} ;# D:d2
mark 1 h; h
rename h {}
mark 2 h; h
proc h {} {return 3} ;# D:d3
mark 3 h; h
