proc mark {n args} {set ::__cur $n; lappend ::__marks $n}
oo::class create C {method m {} {return 1}} ;# D:d1
set o [C new]
$o destroy
mark 1 $o; $o m
