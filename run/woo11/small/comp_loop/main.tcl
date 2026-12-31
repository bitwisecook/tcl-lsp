foreach k [list A B] {
  oo::class create $k {method m {} {{*}[callback h 1]}}
  oo::define $k method h x {return $x}
}
puts [[A new] m]
