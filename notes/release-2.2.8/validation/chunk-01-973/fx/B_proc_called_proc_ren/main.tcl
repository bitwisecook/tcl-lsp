proc mark {n args} {set ::__cur $n; lappend ::__marks $n}
proc h {} {return 1} ;# D:d1
mark 1 h; h
proc r {} {
    rename h h_moved
}
r
mark 2 h_moved; h_moved
mark 3 h; h
