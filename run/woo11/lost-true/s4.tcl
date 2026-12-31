oo::class create X {method z {} {}}
oo::class create C {method k {} {}}
oo::objdefine C mixin X
[C new] z
