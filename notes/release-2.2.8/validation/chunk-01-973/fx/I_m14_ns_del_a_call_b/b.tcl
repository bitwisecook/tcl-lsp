proc mark {n args} {set ::__cur $n; lappend ::__marks $n}
mark 1 ::n::helper; ::n::helper
