set k [string toupper c]
oo::class create $k {method m {} {{*}[callback h 1]}}
oo::define C {method h x {return $x}
self method c x {return $x}}
puts [[C new] m]
