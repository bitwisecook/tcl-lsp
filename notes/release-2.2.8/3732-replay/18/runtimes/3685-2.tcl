puts [catch {namespace upvar nope w a} m]:$m
puts [catch {proc p {} {namespace upvar nope w a}; p} m]:$m
puts $errorCode
