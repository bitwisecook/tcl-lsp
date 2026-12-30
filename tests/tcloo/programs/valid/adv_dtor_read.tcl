oo::class create C {variable n; constructor {} {set n 1}; destructor {puts $n}; method m {} {set n 4; my destroy}}
[C new] m
