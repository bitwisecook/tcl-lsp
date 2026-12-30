oo::class create C {method m {} {llength {a b c}}; constructor {} {namespace eval [self namespace] {proc llength x {return X}}}}
puts [[C new] m]
