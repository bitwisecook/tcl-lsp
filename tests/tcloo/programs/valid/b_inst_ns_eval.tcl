oo::class create C {variable z; method g {} {return $z}}
set c [C new]; namespace eval [info object namespace $c] {variable z 3}; puts [$c g]
