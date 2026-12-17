proc mark {n args} {set ::__cur $n; lappend ::__marks $n}
proc h {} {return 1} ;# D:d1
mark 1 h; h
rename h {}
mark 2 h; if {[catch {h}]} {set x 1}
