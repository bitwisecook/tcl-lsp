proc mark {n args} {set ::__cur $n; lappend ::__marks $n}
proc h {} {return 1} ;# D:d1
mark 1 h; h
while {1} {
    rename h {}
    break
}
mark 2 h; h
