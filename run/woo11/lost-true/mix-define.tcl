oo::class create X {method f {} {}}
oo::class create C {method k {} {}}
oo::define C {constructor {} {oo::objdefine [self] mixin X}}
[C new] nope
