proc mark {n args} {set ::__cur $n; lappend ::__marks $n}
oo::class create h {method m {} {return 1}} ;# D:d1
mark 1 h; h new
rename h h_moved
mark 2 h_moved; h_moved new
mark 3 h; h new
oo::class create h {method m {} {return 1}} ;# D:d2
mark 4 h; h new
