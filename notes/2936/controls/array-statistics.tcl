array set values {first 1 second 2}
set code [catch {array statistics values} result]
puts [list statistics $code [lindex [split $result "\n"] 0]]
puts [list array [array exists values] [array size values] [lsort [array names values]]]
