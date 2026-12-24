# #2172: A deferred parse error's `-errorinfo` omits the `while executing "<malformed command>"` frame
catch {eval {set a 1; set x "}} m o

puts $m
puts $errorInfo
