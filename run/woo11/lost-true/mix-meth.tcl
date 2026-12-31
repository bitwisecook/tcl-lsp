oo::class create X {method f {} {}}
oo::class create C {method go {} {oo::objdefine [self] mixin X}
method k {} {}}
[C new] nope
