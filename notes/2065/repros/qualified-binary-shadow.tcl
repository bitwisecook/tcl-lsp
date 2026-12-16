namespace eval n {}
proc ::n::binary args {return local}
namespace eval n {puts [binary format q 1.0]}
puts [catch {::binary format q 1.0}]
