proc mark {n args} {set ::__cur $n; lappend ::__marks $n}
oo::class create C {method m {} {return 1}} ;# D:d1
C create o
mark 1 o; o m
o destroy
mark 2 o; o m
mark 3 C; C new
