package require tcl::chan::string
set c [tcl::chan::string abc]
puts [read $c]
