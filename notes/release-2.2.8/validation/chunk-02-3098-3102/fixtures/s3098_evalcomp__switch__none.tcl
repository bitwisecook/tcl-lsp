proc Make {} {set v absent; eval set ::$v 1}
switch x {x {Make} default {}}
puts $absent
