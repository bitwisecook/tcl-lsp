proc p {} {
for {set i 0} {$i < 2} {puts $w; incr i} {}
}
p
