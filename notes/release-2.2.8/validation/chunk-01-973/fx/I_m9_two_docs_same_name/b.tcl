proc mark {n args} {set ::__cur $n; lappend ::__marks $n}
proc helper {} {return 2} ;# D:d2
mark 3 helper; helper
