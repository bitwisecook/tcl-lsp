oo::class create A {}
oo::class create B {}
oo::define B {rename ::A {}}
oo::class create A {}
puts ok
