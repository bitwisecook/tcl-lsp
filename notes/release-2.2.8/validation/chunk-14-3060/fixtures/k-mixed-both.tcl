package require tcl::chan::core
package require md5
puts [md5::md5 -hex [info object class [::tcl::chan::core new]]]
