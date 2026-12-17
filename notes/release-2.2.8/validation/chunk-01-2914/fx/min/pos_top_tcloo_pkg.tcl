package require tcltest
oo::class create Make {method m {} {return obj}}
set o [Make new]
$o m
puts $absent
