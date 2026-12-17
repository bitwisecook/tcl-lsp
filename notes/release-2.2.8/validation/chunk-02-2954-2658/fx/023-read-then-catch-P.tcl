proc p {} {
puts [list $x [catch {error e} x]]
}
p
