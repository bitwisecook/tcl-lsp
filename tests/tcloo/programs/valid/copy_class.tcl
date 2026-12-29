oo::class create C {method g {} {return g}}
oo::copy C D
puts [[D new] g]
