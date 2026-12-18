proc p {} {
upvar 0 target alias
set n alias
puts [list [set $n 7] $target]
}
p
