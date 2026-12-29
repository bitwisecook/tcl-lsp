oo::class create P; oo::class create Q; oo::class create C {variable a; variable b c; variable -set a b; mixin -append P; mixin -append Q; superclass -set oo::object; filter -clear; variable -append d; mixin -clear}
puts [info class variables C]
