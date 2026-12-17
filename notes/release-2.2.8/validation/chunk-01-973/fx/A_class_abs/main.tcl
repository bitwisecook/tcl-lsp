proc mark {n args} {set ::__cur $n; lappend ::__marks $n}
oo::class create h {method m {} {return 1}} ;# D:d1
mark 1 h; h new
rename ::h {}
mark 2 h; h new
oo::class create h {method m {} {return 1}} ;# D:d2
mark 3 h; h new
