proc mark {n args} {set ::__cur $n; lappend ::__marks $n}
proc h {} {return 1} ;# D:d1
mark 1 h; h
set flag 1
if {$flag} {
    rename h {}
} else {
    set x 1
}
mark 2 h; h
