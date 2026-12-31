set body {method a {} {return 1}}
oo::class create C $body
puts [[C new] a]
