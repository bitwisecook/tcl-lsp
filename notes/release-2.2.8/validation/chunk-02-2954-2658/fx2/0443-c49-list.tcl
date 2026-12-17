proc p {} {
set k 1
set v x
set l {}
set d {}
set a(1) 0
set b 5
set n 3
puts [list [namespace eval ns {set a(1) 1}] $k]
}
p
