package require tcltest
apply {{n} {proc $n {args} {uplevel #0 {set absent 1}}}} Make
Make new
puts $absent
