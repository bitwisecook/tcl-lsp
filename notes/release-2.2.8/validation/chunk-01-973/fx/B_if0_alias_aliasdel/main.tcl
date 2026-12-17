proc mark {n args} {set ::__cur $n; lappend ::__marks $n}
proc tgt {} {return 1}
interp alias {} h {} tgt ;# D:d1
mark 1 h; h
if {0} {
    interp alias {} h {}
}
mark 2 h; h
