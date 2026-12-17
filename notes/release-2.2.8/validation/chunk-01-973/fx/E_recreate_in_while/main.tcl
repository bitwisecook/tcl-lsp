proc mark {n args} {set ::__cur $n; lappend ::__marks $n}
proc h {} {return 1} ;# D:d1
mark 1 h; h
rename h {}
mark 2 h; h
while {1} {
    proc h {} {return 2} ;# D:d2
    break
}
mark 3 h; h
