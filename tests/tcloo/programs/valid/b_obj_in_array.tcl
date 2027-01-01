oo::class create C {method m {} {return 1}}
set a(x) [C new]; puts [$a(x) m]
