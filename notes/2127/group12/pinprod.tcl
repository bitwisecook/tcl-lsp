set ::errorCode NONE
puts [list [catch {string repeat ab 1073741824} r] $r $::errorCode]
