set seen untouched
foreach "a {b" {one two} {set seen [list $a $b]}
puts $seen
