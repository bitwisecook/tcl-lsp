package require tcltest
apply {{n} {proc $n {args} {return obj}}} Make
Make new
puts $absent
