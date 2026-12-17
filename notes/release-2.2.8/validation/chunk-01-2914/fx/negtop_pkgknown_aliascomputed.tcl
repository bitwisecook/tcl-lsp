package require tcltest
proc Impl {args} {uplevel #0 {set absent 1}}
set t Impl
interp alias {} Make {} $t
Make new
puts $absent
