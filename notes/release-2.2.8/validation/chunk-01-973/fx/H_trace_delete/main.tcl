proc mark {n args} {set ::__cur $n; lappend ::__marks $n}
proc h {} {return 1} ;# D:d1
trace add command h delete {apply {args {}}}
rename h {}
mark 1 h; h
