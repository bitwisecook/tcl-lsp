proc ::value {k} { return $k }
time {namespace ensemble configure ::dict -map [dict replace [namespace ensemble configure ::dict -map] beta ::value]}
puts [dict beta x]
