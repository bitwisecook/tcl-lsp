proc mark {n args} {set ::__cur $n; lappend ::__marks $n}
rename linsert linsert_orig
mark 1 linsert; linsert a 0 b
mark 2 linsert_orig; linsert_orig a 0 b
proc linsert {args} {return}
mark 3 linsert; linsert x
