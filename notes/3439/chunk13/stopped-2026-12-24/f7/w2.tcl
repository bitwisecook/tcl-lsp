proc p {} {array set b {1 2}; incr b(1); return [array exists b]}
puts [p]
