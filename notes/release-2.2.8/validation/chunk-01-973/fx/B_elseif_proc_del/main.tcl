proc mark {n args} {set ::__cur $n; lappend ::__marks $n}
proc h {} {return 1} ;# D:d1
mark 1 h; h
set flag 2
if {$flag == 1} {
    set x 1
} elseif {$flag == 2} {
    rename h {}
}
mark 2 h; h
