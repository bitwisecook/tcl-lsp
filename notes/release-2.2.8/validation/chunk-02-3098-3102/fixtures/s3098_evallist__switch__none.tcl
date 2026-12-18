proc Make {} {eval [list set ::absent 1]}
switch x {x {Make} default {}}
puts $absent
