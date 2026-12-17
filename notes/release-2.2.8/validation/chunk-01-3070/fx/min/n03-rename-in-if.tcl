namespace eval n {proc foo {} {return F}}
if {1} {rename ::n::foo ::n::bar}
puts [catch {::n::bar} v]$v
puts [catch {::n::foo} v]$v
