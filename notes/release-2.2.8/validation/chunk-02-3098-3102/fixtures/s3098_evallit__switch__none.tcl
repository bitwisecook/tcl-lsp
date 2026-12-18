proc Make {} {eval {set ::absent 1}}
switch x {x {Make} default {}}
puts $absent
