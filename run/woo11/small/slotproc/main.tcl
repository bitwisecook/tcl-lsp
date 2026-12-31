rename ::oo::define::mixin ::oo::define::mixin0
proc ::oo::define::mixin args {}
oo::class create M {}
oo::class create A {mixin -twice M}
