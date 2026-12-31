oo::class create C {method "odd name" {} {return on}; method + {a} {return $a}; method get-x {} {return gx}}
set c [C new]; puts [$c "odd name"][$c + 1][$c get-x]
