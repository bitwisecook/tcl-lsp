set v(k) 1
set ::errorCode NONE
set code [catch {set v 2} result]
puts [list $code $result $::errorCode $v(k)]
set ::errorCode NONE
set code [catch {incr v} result]
puts [list $code $result $::errorCode $v(k)]
set amount 2
set ::errorCode NONE
set code [catch {incr v $amount} result]
puts [list $code $result $::errorCode $v(k)]
set c incr
set ::errorCode NONE
set code [catch {$c v $amount} result]
puts [list $code $result $::errorCode $v(k)]
set ::errorCode NONE
set code [catch {incr v abc} result]
puts [list $code $result $::errorCode $v(k)]
puts [list [incr v(k)] $v(k)]
