namespace eval ::aliasProbe {
    proc local {} {return local}
}
set token [interp alias {} ::aliasProbe::such {} list {a b} {}]
puts [list token $token describe [interp alias {} $token] relative [interp alias {} aliasProbe::such]]
rename ::aliasProbe::such ::aliasProbe::moved
puts [list after_rename [interp alias {} $token] at_new_name [interp alias {} ::aliasProbe::moved]]
set reused [interp alias {} ::aliasProbe::such {} list second]
puts [list reused $reused original [interp alias {} $token]]
set retired [catch {rename ::aliasProbe::moved {}}]
puts [list after_retire $retired [interp alias {} $token] current [interp alias {} $reused]]
proc ::aliasProbe::such {} {return replacement}
puts [list after_replace [interp alias {} $reused]]
