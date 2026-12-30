oo::class create C {constructor {} {link foo {bar foo}}; method foo {{x 1}} {return $x}; method m {} {return [foo][bar 3]}}
puts [[C new] m]
