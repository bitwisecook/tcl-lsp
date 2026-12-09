set x {[set ::pwned 1]}
catch {set r $x}
puts "catch pwned=[info exists ::pwned]"
unset -nocomplain ::pwned
foreach i {1} {set r $x}
puts "foreach pwned=[info exists ::pwned]"
unset -nocomplain ::pwned
namespace eval ns "set r $x"
puts "nseval pwned=[info exists ::pwned]"
unset -nocomplain ::pwned
proc p {} "set r $x"
puts "proc rc=[catch p msg] msg=$msg pwned=[info exists ::pwned]"


