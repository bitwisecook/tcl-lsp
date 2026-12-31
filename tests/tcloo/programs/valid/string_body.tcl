oo::class create C "method a {} {return a}\nmethod b {} {return b}"
puts [[C new] b]
