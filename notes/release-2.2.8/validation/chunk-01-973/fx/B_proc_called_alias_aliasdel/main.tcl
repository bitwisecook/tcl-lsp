proc mark {n args} {set ::__cur $n; lappend ::__marks $n}
proc tgt {} {return 1}
interp alias {} h {} tgt ;# D:d1
mark 1 h; h
proc r {} {
    interp alias {} h {}
}
r
mark 2 h; h
