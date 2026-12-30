proc two {a b} {}
oo::class create B {forward f two 1}
[B new] f 2 3
