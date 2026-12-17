proc mark {n args} {set ::__cur $n; lappend ::__marks $n}
proc tgt {} {return 1} ;# D:d1
interp alias {} h {} tgt
interp alias {} h {}
