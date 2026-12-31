oo::class create A {private method p {} {}}
oo::class create B {superclass A; method m {} {my p}}
[B new] m
