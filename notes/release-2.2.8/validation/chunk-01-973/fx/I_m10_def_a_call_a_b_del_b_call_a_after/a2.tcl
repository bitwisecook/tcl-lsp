proc mark {n args} {set ::__cur $n; lappend ::__marks $n}
mark 2 helper; helper
