proc p {} {set x [list pre[yield PAUSE]post]; return $x}
puts [coroutine co p]
puts [co RESUME]
