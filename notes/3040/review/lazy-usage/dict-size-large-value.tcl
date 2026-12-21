set d [dict create key [string repeat x 10000000]]
puts [list ensemble [time {dict size $d} 100]]
puts [list direct [time {::tcl::dict::size $d} 100]]
