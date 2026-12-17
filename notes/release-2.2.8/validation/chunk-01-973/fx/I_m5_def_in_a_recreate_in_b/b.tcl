proc mark {n args} {set ::__cur $n; lappend ::__marks $n}
rename helper {}
mark 1 helper; helper
proc helper {} {return 2} ;# D:d2
mark 2 helper; helper
