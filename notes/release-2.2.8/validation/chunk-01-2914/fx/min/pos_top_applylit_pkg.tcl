package require tcltest
apply {{} {proc Make {args} {return obj}}}
Make new
puts $absent
