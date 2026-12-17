proc mark {n args} {set ::__cur $n; lappend ::__marks $n}
proc h {} {return 1} ;# D:d1
mark 1 h; h
rename h {}
mark 2 h; h
proc other {} {return 2} ;# D:d2
if {0} {interp alias {} h {} other}
mark 3 h; h
