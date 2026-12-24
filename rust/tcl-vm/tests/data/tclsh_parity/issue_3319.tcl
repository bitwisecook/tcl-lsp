# #3319: TclVM 8.4 miscompile: a procedure loses the result of a `switch` that ends it
proc p {} {foreach i {} {}; if {1} {}; switch -- 1 {a {puts [catch {} e]} default {set x 1}}}
puts <[p]>
