oo::class create C {variable data; method put {k v} {set data($k) $v}; method keys {} {lsort [array names data]}; method has {k} {info exists data($k)}; method del {k} {unset data($k)}}
set c [C new]; $c put a 1; $c put b 2; $c del a; puts [$c keys][$c has a]
