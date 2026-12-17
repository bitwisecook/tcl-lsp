proc mark {n args} {set ::__cur $n; lappend ::__marks $n}
proc h {} {return 1} ;# D:d1
proc r {} {
    rename h {}
}
r
mark 1 h; h
proc h {} {return 2} ;# D:d2
mark 2 h; h
