proc x {} {return RAN}
proc p {} {
foreach i {1 2 3} { puts [list a [if {$i==2} break]]; puts $i }
puts end
}
p

