proc tr args {error STOP {} MYCODE}
proc tr2 args {error STOP}
set tv 1
trace add variable tv read tr
set errorCode PRE
puts [list incr [catch {incr tv} m] $m $errorCode]
set errorCode PRE
puts [list lappend [catch {lappend tv x} m] $m $errorCode]
array set av {k 1}
trace add variable av read tr
set errorCode PRE
puts [list incr-elem [catch {incr av(k)} m] $m $errorCode]
set errorCode PRE
puts [list lappend-elem [catch {lappend av(k) x} m] $m $errorCode]
set t2 1
trace add variable t2 read tr2
set errorCode PRE
puts [list incr-plain [catch {incr t2} m] $m $errorCode]
proc p {} {set q 1; trace add variable q read tr; set ::errorCode PRE; incr q; set ::errorCode}
puts [list proc-incr [catch p m] $m]
proc p2 {} {set q 1; trace add variable q read tr; set ::errorCode PRE; lappend q x; set ::errorCode}
puts [list proc-lappend [catch p2 m] $m]
set errorCode PRE
puts [list set [catch {set tv} m] $m $errorCode]
