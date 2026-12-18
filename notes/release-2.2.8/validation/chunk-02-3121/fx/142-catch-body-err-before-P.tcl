proc p {} {
puts [list [catch {error e}] $x]
}
p
