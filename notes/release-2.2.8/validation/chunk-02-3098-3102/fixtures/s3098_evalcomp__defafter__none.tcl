catch {Make}
proc Make {} {set v absent; eval set ::$v 1}
puts $absent
