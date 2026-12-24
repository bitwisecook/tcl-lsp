proc p {} {set a x; set b y; set c z}
puts [p]
puts [catch {set a x; set b y; set c z} m],$m
puts [eval {set a x; set b y; set c w}]
