proc mark {n args} {set ::__cur $n; lappend ::__marks $n}
oo::class create C {method m {} {return 1}} ;# D:d1
C destroy
oo::class create C {method m {} {return 2}} ;# D:d2
mark 1 C; C new
