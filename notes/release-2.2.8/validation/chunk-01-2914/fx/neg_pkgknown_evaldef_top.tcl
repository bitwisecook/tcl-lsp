package require tcltest
set def {proc Make {args} {uplevel #0 {set absent 1}}}
eval $def
Make new
puts $absent
