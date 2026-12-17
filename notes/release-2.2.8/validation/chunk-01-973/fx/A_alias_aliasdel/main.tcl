proc mark {n args} {set ::__cur $n; lappend ::__marks $n}
proc tgt {} {return 1}
interp alias {} h {} tgt ;# D:d1
mark 1 h; h
interp alias {} h {}
mark 2 h; h
interp alias {} h {} tgt ;# D:d2
mark 3 h; h
