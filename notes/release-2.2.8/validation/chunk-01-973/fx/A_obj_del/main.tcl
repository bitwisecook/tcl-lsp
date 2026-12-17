proc mark {n args} {set ::__cur $n; lappend ::__marks $n}
oo::class create K {method m {} {return 1}}
K create h ;# D:d1
mark 1 h; h m
rename h {}
mark 2 h; h m
K create h ;# D:d2
mark 3 h; h m
