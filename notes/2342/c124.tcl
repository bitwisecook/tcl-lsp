proc fail {code args} {error STOP {} $code}
trace variable w w {fail MYCODE}
set errorCode PRE
puts [list [catch {set w 1} m] $m $errorCode]
trace variable r r {fail MYCODE}
set r 1
set errorCode PRE
puts [list [catch {set r} m] $m $errorCode]
set errorCode PRE
puts [list [catch {lappend r x} m] $m $errorCode]
puts [list [catch {set r} m] $m $errorCode]
