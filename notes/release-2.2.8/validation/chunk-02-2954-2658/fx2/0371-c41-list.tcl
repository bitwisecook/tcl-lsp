proc p {} {
set k 1
set v x
set l {}
set d {}
set a(1) 0
set b 5
set n 3
puts [list [set a([incr n]) 1] $k]
}
p
