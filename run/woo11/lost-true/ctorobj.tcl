oo::class create C {method k {} {}
constructor {} {oo::objdefine [self] method z {} {}}}
[C new] nope
