proc show args {puts $args}
if {[info commands ::tcl::string::length] ne ""} {trace add execution ::tcl::string::length {enter leave} show}
proc p {} {string length abcd}
puts [p]; string length ab
