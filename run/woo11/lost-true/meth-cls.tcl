oo::class create C {method k {} {}}
oo::define C {constructor {} {oo::objdefine [self] method z {} {}}}
C z
