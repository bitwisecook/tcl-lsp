proc mark {n args} {set ::__cur $n; lappend ::__marks $n}
proc h {} {return 1} ;# D:d1
rename h g
if {[llength [info commands h]]} {
    mark 1 h; h
}
if {[llength [info commands g]]} {
    mark 2 g; g
}
