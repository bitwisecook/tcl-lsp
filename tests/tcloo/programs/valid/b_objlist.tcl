oo::class create C {method m {} {return 1}}
foreach o [list [C new] [C new]] {puts [$o m]; $o destroy}
