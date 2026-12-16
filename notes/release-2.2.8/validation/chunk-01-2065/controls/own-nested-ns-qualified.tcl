namespace eval a::b {}
proc ::a::b::format args {return local}
namespace eval a::b {puts [format %b 5]}
puts [catch {::format %b 5}] ;# BUILTIN
namespace eval a {puts [catch {format %b 5}]} ;# BUILTIN
puts [a::b::format %b 5]
puts [::a::b::format %b 5]
