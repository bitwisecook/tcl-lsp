oo::class create B {constructor {} {my variable n; set n 1}; method g {} {return $n}}
[B new] g
