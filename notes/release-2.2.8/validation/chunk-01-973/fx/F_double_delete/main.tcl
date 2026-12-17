proc mark {n args} {set ::__cur $n; lappend ::__marks $n}
proc a {} {return 1} ;# D:d1
rename a {}
catch {rename a {}}
mark 1 a; a
