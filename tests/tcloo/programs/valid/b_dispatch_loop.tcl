oo::class create C {method a {} {return a}; method b {} {return b}}
set c [C new]
foreach m [info class methods C] {puts [$c $m]}
