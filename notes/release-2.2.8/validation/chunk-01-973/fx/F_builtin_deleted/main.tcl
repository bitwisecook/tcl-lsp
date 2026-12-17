proc mark {n args} {set ::__cur $n; lappend ::__marks $n}
rename lrange {}
mark 1 lrange; lrange {a b} 0 0
