oo::class create C {method m {} {{*}[callback nope]}}
[C new] m
