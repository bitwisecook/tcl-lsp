proc Impl {} {set ::absent 1}
interp alias {} Make {} Impl
switch x {x {Make} default {}}
puts $absent
