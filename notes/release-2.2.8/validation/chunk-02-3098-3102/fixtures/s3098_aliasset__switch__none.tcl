interp alias {} Make {} set ::absent 1
switch x {x {Make} default {}}
puts $absent
