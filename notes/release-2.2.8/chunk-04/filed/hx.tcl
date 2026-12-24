### hx1
proc e x {binary scan $x H* h; puts $h}
proc p {} {set l "a\x1a"; e "x${l}b"; e "${l}c1"}
p
### hx2
proc e x {binary scan $x H* h; puts $h}
proc p {} {set l "\r"; e "x${l}b"; e "$l\101"; set k "\x01"; e "${k}a"}
p
### hx3
proc e x {binary scan $x H* h; puts $h}
proc p {} {set l "a\x1a"; append l b; e $l; set r a; append r \r; append r beef; e $r}
p
### hx4
proc p {} {set t {"b"}; return [expr $t=="b"]}
puts [catch p m]:$m
