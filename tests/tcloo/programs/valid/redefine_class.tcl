oo::class create C {method a {} {return 1}}
C destroy
oo::class create C {method b {x} {return $x}}
puts [[C new] b 2]
