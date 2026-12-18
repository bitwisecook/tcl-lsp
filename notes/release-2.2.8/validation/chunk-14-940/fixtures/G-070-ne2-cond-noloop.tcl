set ys {a b}
if {[llength $argv]} {lappend ys c}
puts [llength $ys]
