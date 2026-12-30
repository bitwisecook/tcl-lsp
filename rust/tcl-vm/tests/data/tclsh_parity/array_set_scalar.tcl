# #3573: what `array set` names when its variable is a scalar, alone and inside another command's word
set a 1
puts [catch {array set a {x 1}} m]:$m:$errorCode
puts "[catch {array set a {x 1}} m]:$m"
puts [list [catch {array set a {x 1 y 2}} m] $m]
puts [string length [catch {array set a {x 1}} m]]:$m
puts [catch {array set a {}} m]:$m
puts [catch {array set a {x}} m]:$m
proc p {} {
    set a 1
    puts [catch {array set a {x 1}} m]:$m
    puts [list [catch {array set a {x 1}} m] $m]
    puts [catch {array set a {}} m]:$m
    set k {x 1}
    puts [list [catch {array set a $k} m] $m]
}
p
puts $errorInfo
namespace eval n {
    variable v 1
    puts [list [catch {array set v {x 1}} m] $m]
    puts [list [catch {array set ::n::v {x 1}} m] $m]
}
