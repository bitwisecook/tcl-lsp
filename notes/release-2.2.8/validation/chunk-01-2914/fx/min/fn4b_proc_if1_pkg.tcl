package require tcltest
if {1} {proc Make {args} {return obj}}
Make new
puts $absent
