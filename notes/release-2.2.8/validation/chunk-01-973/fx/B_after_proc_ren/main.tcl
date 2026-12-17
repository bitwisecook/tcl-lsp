proc mark {n args} {set ::__cur $n; lappend ::__marks $n}
proc h {} {return 1} ;# D:d1
mark 1 h; h
after 0 {
    rename h h_moved
}
update
mark 2 h_moved; h_moved
mark 3 h; h
