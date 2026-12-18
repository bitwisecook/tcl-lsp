proc ::value {k} { return $k }
fileevent stdin readable {namespace ensemble configure ::dict -map [dict replace [namespace ensemble configure ::dict -map] beta ::value]}
puts [dict beta x]
