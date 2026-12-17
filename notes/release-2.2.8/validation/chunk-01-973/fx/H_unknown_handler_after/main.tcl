proc mark {n args} {set ::__cur $n; lappend ::__marks $n}
proc h {} {return 1} ;# D:d1
rename h {}
mark 1 h; h
proc unknown {args} {return handled}
mark 2 h; h
