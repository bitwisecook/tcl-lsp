namespace eval n {}
proc ::n::format args {return local}
namespace eval n {puts [format %b 5]}
rename ::n::format ::n::fmt2
namespace eval n {puts [catch {format %b 5}]} ;# BUILTIN
namespace eval n {puts [fmt2 %b 5]}
rename ::n::fmt2 {}
