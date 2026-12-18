proc ::value {k} { return $k }
foreach item $::argv {namespace ensemble configure ::dict -map [dict replace [namespace ensemble configure ::dict -map] beta ::value]}
puts [dict beta x]
