proc mark {n args} {set ::__cur $n; lappend ::__marks $n}
oo::object create ob
oo::objdefine ob {method m {} {return 1}}
mark 1 ob; ob m
ob destroy
mark 2 ob; ob m
