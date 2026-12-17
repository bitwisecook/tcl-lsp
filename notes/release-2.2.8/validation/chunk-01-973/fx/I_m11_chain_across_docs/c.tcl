proc mark {n args} {set ::__cur $n; lappend ::__marks $n}
mark 1 helper; helper
mark 2 saved; saved
mark 3 current; current
