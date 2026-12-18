proc p {} {
rename upvar myup
myup 0 target alias
puts [list [set alias 7] $target]
}
p
