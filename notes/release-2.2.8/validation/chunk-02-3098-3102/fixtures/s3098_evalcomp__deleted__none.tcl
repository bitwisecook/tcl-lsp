proc Make {} {set v absent; eval set ::$v 1}
rename Make {}
catch {Make}
puts $absent
