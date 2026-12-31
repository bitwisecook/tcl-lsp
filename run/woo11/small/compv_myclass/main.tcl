set k [string toupper c]
oo::class create $k {method m {} {myclass c 1}}
oo::define $k {method h x {return $x}
self method c x {return $x}}
puts [[$k new] m]
