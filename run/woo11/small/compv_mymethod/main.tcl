set k [string toupper c]
oo::class create $k {method m {} {{*}[mymethod h 1]}}
oo::define $k {method h x {return $x}
self method c x {return $x}}
puts [[$k new] m]
