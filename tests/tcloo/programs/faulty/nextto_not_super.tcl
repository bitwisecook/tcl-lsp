oo::class create Z {method m {} {}}
oo::class create A {method m {} {nextto Z}}
[A new] m
