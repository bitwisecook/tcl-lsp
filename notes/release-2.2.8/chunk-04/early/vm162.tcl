puts [string length [string repeat a 010]]
puts [catch {string length [string repeat a { 010 }]} m]:$m
puts [llength [lrepeat 010 a]]
proc p {} {list [string length [string repeat a 010]] [llength [lrepeat 010 a]] [split {} {}] [llength [split {} ,]] [llength [split "" ""]]}
puts [p]
puts [llength [split {} ,]]
puts [catch {lrepeat 0 a} m]:$m
puts [catch {string repeat a 09} m]:$m
