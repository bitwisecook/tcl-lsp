proc mark {n args} {set ::__cur $n; lappend ::__marks $n}
proc helper {} {return 1} ;# D:d1
mark 1 helper; helper
