oo::class create P; oo::class create Q
oo::class create C {mixin P; mixin -appendifnew P Q; mixin -remove P; variable a b; variable -remove a; variable -prepend z}
puts [info class mixins C][info class variables C]
