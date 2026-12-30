oo::class create Longname {variable counter_value; constructor {initial_value} {set counter_value $initial_value}; method get_value {} {return $counter_value}; method peek {vname} {my variable $vname; return [set $vname]}}
set longobject [Longname new 5]; puts [$longobject get_value][$longobject peek counter_value]
puts [info class variables Longname][info object vars $longobject]
