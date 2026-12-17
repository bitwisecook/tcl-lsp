package require tcltest
oo::class create Make {method m {} {uplevel #0 {set absent 1}}}
set o [Make new]
$o m
puts $absent
