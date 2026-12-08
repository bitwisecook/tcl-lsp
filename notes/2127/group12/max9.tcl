set ::errorCode NONE
puts [list [catch {string repeat ab 9223372036854775807} r] $r $::errorCode]
set ::errorCode NONE
puts [list [catch {string repeat ab 9223372036854775806} r] $r $::errorCode]
set ::errorCode NONE
puts [list [catch {string repeat ab 5000000000000000000} r] $r $::errorCode]
