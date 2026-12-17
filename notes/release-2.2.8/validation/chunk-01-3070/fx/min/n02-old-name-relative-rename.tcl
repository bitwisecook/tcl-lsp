namespace eval n {proc foo {} {return F}}
rename n::foo n::bar
puts [catch {n::bar} v]$v
puts [catch {n::foo} v]$v
puts [catch {::n::foo} v]$v
