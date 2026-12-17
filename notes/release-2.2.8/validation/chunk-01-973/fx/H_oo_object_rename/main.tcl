proc mark {n args} {set ::__cur $n; lappend ::__marks $n}
oo::class create C {method m {} {return 1}} ;# D:d1
C create o
rename o o2
mark 1 o; o m
mark 2 o2; o2 m
