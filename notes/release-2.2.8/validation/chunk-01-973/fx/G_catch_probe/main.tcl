proc mark {n args} {set ::__cur $n; lappend ::__marks $n}
proc h {} {return 1} ;# D:d1
rename h {}
if {[catch {h}]} {
    proc h {} {return 2} ;# D:d2
}
mark 1 h; h
