proc mark {n args} {set ::__cur $n; lappend ::__marks $n}
oo::class create C {method m {} {return 1}; method kill {} {my destroy}} ;# D:d1
C create o
mark 1 o; o m
o kill
mark 2 o; o m
