namespace eval n {proc foo {} {return F}}
namespace eval m {}
rename ::n::foo ::m::foo
puts [catch {::m::foo} v]$v
namespace eval n {puts [catch {foo} v]$v}
puts [catch {n::foo} v]$v
