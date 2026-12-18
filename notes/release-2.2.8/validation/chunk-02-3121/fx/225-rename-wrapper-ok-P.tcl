proc p {} {
rename set _set
proc set {args} {uplevel 1 [list _set {*}$args]}
puts [list [set x 1] $x]
}
p
