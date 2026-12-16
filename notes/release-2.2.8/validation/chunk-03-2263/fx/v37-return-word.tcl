proc r {} { set x 1; return [unset x]; }
proc p {} { set x 1; puts [list [r] [catch {set x}]] ; set x 2; return [unset x] }
puts [p]
