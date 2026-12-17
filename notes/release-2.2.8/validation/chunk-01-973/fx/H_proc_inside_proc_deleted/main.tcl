proc mark {n args} {set ::__cur $n; lappend ::__marks $n}
proc outer {} {proc inner {} {return 1}; rename inner {}}
outer
mark 1 inner; inner
