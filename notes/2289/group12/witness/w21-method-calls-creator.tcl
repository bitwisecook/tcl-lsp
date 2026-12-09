proc New {} {interp create c}
oo::class create C {method m {} {New}}
[C new] m
interp eval c {puts [set x VALUE]}
