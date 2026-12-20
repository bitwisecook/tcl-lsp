set d {key 9223372036854775807}
dict incr d key
puts [dict get $d key]
