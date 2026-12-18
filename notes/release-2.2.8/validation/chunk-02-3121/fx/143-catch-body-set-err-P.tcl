proc p {} {
puts [list [catch {set x 1; error e}] $x]
}
p
