oo::class create C {variable n; constructor {} {set n 1}; method a {} {return [expr {$n + 1}]}; method b {} {set n 5}}
set c [C new]; $c b; puts [$c a]
