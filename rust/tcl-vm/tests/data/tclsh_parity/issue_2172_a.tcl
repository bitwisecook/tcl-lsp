# #2172: A deferred parse error's `-errorinfo` omits the `while executing "<malformed command>"` frame
set c catch
set code [$c {set a 1; set x "} m o]
puts [dict get $o -errorinfo]
