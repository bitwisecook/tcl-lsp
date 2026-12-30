oo::class create C {variable v; constructor {} {set v 1}; method g {} {return $v}; method <cloned> {src} {next $src; set v 2}}
set a [C new]; set b [oo::copy $a]; oo::copy $a named
puts [$a g][$b g][named g]
