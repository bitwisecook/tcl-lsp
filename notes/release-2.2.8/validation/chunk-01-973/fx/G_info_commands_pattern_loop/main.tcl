proc mark {n args} {set ::__cur $n; lappend ::__marks $n}
proc h {} {return 1} ;# D:d1
rename h {}
foreach c [info commands h] {
    mark 1 h; h
}
