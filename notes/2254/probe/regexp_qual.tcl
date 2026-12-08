set args [list {^(\d+)$} 42]
puts [regexp {*}$args]
puts [::regexp {^(\w+)$} abc]
