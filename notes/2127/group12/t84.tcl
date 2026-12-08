set ::errorCode NONE
puts [list [catch {string repeat abc 1000000000} r] [string range $r 0 80] $::errorCode]
