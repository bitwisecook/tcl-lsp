oo::class create C {::oo::define::method m {x} {return $x}}
puts [[C new] m 1]
