proc p {} {
proc catch {args} {return 0}
puts [list [catch {error e} x] $x]
}
p
