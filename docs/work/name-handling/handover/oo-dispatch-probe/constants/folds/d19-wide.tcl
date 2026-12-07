proc p {} { return [expr {wide(9223372036854775807) + 1}] }
set boundary [p]
# Move one step past the boundary before the build-dependent C8.4
# integer string updater can observe the most negative integer.
puts [expr {$boundary + 1}]
