proc mark {n args} {set ::__cur $n; lappend ::__marks $n}
rename helper {}
mark 2 helper; helper
