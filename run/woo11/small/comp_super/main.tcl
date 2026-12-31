set k [string toupper c]
oo::class create $k {method m {} {{*}[callback h 1]}}
oo::class create D {superclass C; method h x {return $x}}
puts [[D new] m]
