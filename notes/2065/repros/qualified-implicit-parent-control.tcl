namespace eval n::inner {}
proc ::n::format args {return local}
namespace eval n {puts [format %b 5]}
puts [catch {::format %b 5}]
