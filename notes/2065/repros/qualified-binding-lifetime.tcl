namespace eval n {}
proc ::n::format args {return local}
namespace eval n {puts [format %d 5]}
rename ::n::format {}
namespace eval n {puts [format %d 5]}
proc ::format args {return global}
namespace eval n {puts [::format %d 5]}
