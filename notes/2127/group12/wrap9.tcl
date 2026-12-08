set ::errorCode NONE
puts [list [catch {string repeat abc 6148914691236517206} r] [string range $r 0 80] $::errorCode]
