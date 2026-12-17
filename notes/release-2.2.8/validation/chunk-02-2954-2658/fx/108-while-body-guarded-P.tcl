proc p {} {
set i 0
while {$i < 2} {if {$i} {puts $w} else {set w 1}; incr i}
}
p
