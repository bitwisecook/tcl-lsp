oo::class create A {destructor {puts A}}
oo::class create B {superclass A; destructor {puts B; next}}
[B new] destroy
