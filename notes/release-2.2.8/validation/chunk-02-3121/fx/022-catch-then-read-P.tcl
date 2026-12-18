proc p {} {
puts [list [catch {error e} x] $x]
}
p
