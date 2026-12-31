oo::class create B {variable n; constructor {n} {set n $n}; method g {} {return $n}}
[B new 3] g
