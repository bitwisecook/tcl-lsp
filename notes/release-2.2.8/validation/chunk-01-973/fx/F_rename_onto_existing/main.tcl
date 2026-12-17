proc mark {n args} {set ::__cur $n; lappend ::__marks $n}
proc a {} {return 1} ;# D:d1
proc b {} {return 2} ;# D:d2
catch {rename a b}
mark 1 a; a
mark 2 b; b
