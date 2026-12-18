proc noop {args} {}
interp alias {} incr {} noop
puts [list [incr x] $x]
