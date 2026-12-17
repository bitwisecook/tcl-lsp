proc mark {n args} {set ::__cur $n; lappend ::__marks $n}
oo::class create C {method m {} {return 1}} ;# D:d1
mark 1 C; C new
C destroy
mark 2 C; C new
