proc p {c} {set r 0; set s 0; if {$c || ([set r 1] || [set s 1])} {}; puts "$r $s"}
p 1
p 0
