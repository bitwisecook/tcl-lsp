proc mark {n args} {set ::__cur $n; lappend ::__marks $n}
proc Helper {} {return 1} ;# D:d1
rename Helper {}
mark 1 Helper; Helper
mark 2 helper; helper
