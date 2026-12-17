proc mark {n args} {set ::__cur $n; lappend ::__marks $n}
proc h {} {return 1} ;# D:d1
rename h {}
set ok [expr {[llength [info commands h]] ? [h] : 0}]
mark 1 h; h
