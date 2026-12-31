oo::class create X {method z {} {}}
oo::class create C {method k {} {}}
oo::define C {constructor {} {oo::objdefine [self] mixin X}}
C z
