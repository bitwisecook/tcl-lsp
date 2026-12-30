oo::class create Q {constructor {} {oo::objdefine [self] method late {a} {return $a}}}
set q [Q new]; puts [$q late 1]
