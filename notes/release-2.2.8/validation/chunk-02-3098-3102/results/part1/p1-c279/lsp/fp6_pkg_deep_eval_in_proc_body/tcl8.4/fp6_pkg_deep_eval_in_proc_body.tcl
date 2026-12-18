package require tcltest
set ::code {set ::absent 1}
proc Make {args} {eval $::code}
Make new
puts $absent
