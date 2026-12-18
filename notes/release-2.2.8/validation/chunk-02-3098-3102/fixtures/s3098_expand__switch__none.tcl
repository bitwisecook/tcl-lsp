proc Make {} {set cmd {set ::absent 1}; {*}$cmd}
switch x {x {Make} default {}}
puts $absent
