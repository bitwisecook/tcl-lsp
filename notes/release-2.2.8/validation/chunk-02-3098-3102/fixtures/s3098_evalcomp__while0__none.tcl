proc Make {} {set v absent; eval set ::$v 1}
while {0} {Make}
puts $absent
