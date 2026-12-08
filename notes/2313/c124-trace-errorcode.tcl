proc tr args {error STOP}
set tv 1
trace add variable tv read tr
puts [list [catch {set tv} m] $m $errorCode]
