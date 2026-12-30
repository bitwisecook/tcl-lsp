oo::class create C {private variable x; private method p {} {return p}; private {method q {} {return q}; variable y}; constructor {} {set x 1; set y 2}; method t {o} {return [my p][my q]$x$y[$o p]}}
puts [[C new] t [C new]]
