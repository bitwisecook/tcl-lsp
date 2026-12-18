proc Make {} {eval [list set ::absent 1]}
while {0} {Make}
puts $absent
