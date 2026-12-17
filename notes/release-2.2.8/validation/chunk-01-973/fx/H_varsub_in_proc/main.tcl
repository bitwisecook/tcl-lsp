proc mark {n args} {set ::__cur $n; lappend ::__marks $n}
proc h {} {return 1} ;# D:d1
proc del {n} {rename $n {}}
del h
mark 1 h; h
