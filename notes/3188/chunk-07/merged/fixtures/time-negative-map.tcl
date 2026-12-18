proc ::value {k} { return $k }
time {namespace ensemble configure ::dict -map [dict replace [namespace ensemble configure ::dict -map] beta ::value]} -1
puts [dict beta x]
