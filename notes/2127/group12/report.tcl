set ::errorCode NONE
puts [list [catch {string repeat ab 100000000000} r] $r $::errorCode]
