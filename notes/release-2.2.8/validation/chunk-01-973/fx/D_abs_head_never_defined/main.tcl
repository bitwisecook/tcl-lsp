proc mark {n args} {set ::__cur $n; lappend ::__marks $n}
mark 1 ::never_defined; ::never_defined
