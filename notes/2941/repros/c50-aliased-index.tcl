proc linked {v} {global b; set b(::seen) $v; return $b(::seen)}
puts [list [linked 4] $::b(::seen)]
