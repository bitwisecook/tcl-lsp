namespace eval a::b {proc format args {return local}}
namespace eval a::b {puts [format %b 5]}
namespace delete a
namespace eval a::b {puts [catch {format %b 5}]} ;# BUILTIN
puts [catch {a::b::format %b 5}]
