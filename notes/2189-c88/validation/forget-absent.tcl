set ::errorCode NONE
puts [list [catch {package forget witness} result] $result $::errorCode]
