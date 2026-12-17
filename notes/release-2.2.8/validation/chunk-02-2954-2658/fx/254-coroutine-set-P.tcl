proc p {} {
proc cr {} {set x 1; yield}
coroutine c cr
puts $x
}
p
