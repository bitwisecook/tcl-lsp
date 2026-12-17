proc mark {n args} {set ::__cur $n; lappend ::__marks $n}
proc h {} {return 1} ;# D:d1
trace add command h rename {apply {args {}}}
rename h g
mark 1 h; h
mark 2 g; g
