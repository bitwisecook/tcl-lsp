proc Make {} {uplevel #0 {set absent 1}}
switch x {x {Make} default {}}
puts $absent
