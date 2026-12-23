proc p {} {foreach i {} {}; if {1} {}; switch -- 1 {a {puts [catch {} e]} default {set x 1}}}
puts <[p]>
