# #2672: tclvm string index and split differ from C Tcl on supplementary characters
puts [list [string length {😀}] [scan [string index {😀} 0] %c] [llength [split {😀} {}]]]
