oo::class create C {method r {} {set u 1; set v [self]; return ok}; method t {} {set msg hi; return [my fmt msg]}; method fmt {vn} {upvar 1 $vn m; return <$m>}}
set c [C new]; puts [$c r][$c t]
