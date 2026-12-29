set body {method a {} {return 1}}
oo::class create C {eval $::body}
puts [[C new] a]
