# Unsetting an element the array does not hold leaves its searches running.
array set a {x 1}
set s [array startsearch a]
puts [catch {unset a(nope)} message]:$message
puts [catch {array nextelement a $s} message]:$message
puts [catch {unset a(x)} message]:$message
puts [catch {array nextelement a $s} message]:$message
