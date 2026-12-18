proc Make {} {apply {{} {set ::absent 1}}}
switch x {x {Make} default {}}
puts $absent
