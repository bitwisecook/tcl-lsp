oo::class create A {}
oo::class create B {A destroy}
oo::class create A {}
puts ok
