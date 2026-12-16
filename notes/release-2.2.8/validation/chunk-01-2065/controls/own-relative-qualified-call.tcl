namespace eval n {}
proc ::n::format args {return local}
puts [n::format %b 5]
puts [::n::format %b 5]
namespace eval n {puts [::n::format %b 5]}
namespace eval other {puts [catch {n::format %b 5}]}
