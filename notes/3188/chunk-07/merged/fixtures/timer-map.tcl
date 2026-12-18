proc ::value {k} { return $k }
after 0 {namespace ensemble configure ::dict -map [dict replace [namespace ensemble configure ::dict -map] beta ::value]}
puts [dict beta x]
