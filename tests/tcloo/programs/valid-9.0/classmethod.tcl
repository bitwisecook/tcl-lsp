oo::class create C {classmethod find {x} {return [self]$x}; method z {} {return [my find 2]}; method y {} {myclass find 3}}
oo::class create D {superclass C}
puts [C find 1][D find 1][[D new] z][[C new] y]
