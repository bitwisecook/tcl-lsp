proc p {} {puts [unset ::g]}
set g 1
p
puts $g
