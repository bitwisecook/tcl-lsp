proc mark {n args} {set ::__cur $n; lappend ::__marks $n}
proc h {} {return 1} ;# D:d1
rename h {}
mark 1 h; h
if {![llength [info commands h]]} {
    proc h {} {return 2} ;# D:d2
}
mark 2 h; h
