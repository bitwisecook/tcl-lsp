proc mark {n args} {set ::__cur $n; lappend ::__marks $n}
rename saved current
