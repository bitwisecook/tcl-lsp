oo::class create B {method m {} {return 1; puts dead}}
[B new] m; error x
