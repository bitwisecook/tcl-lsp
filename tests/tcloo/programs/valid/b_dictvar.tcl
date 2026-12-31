oo::class create C {variable d; constructor {} {set d [dict create]}; method s {k v} {dict set d $k $v}; method w {} {dict with d {return $a}}}
set c [C new]; $c s a 5; puts [$c w]
