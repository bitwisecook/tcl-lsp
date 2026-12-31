oo::class create X {method f {} {}}
oo::class create C {method k {} {}}
oo::objdefine C mixin X
[C new] nope
