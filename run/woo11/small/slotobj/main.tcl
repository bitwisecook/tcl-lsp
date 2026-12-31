oo::objdefine ::oo::define::mixin {method -twice args {tailcall my -append {*}$args}
export -twice}
oo::class create M {}
oo::class create A {mixin -twice M}
