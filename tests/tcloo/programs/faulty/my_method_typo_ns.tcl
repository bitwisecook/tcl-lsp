namespace eval q {oo::class create B {method m {} {my n}}}
[q::B new] m
