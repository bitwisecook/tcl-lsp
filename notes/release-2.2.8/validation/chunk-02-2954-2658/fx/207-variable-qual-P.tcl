proc p {} {
variable v
puts [list [set ::v 7] $v]
}
p
