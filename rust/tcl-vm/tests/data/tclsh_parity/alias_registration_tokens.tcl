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
proc rehome_new {old new op} {
    rename ::aliasProbe::active ::aliasProbe::republished
}
set prior [interp alias {} ::aliasProbe::active {} list original]
rename ::aliasProbe::active ::aliasProbe::retired
trace add command ::aliasProbe::retired delete rehome_new
set live [interp alias {} ::aliasProbe::active {} list latest]
puts [list reentrant $live [interp alias {} $live]     [info commands ::aliasProbe::republished] [info commands ::aliasProbe::active]]
catch {trace remove command ::aliasProbe::retired delete rehome_new}
namespace eval ::aliasProbe {
    set written [interp alias {} inner::alias {} list nested]
    puts [list lexical $written [namespace exists ::aliasProbe::inner]         [namespace exists ::inner] [::aliasProbe::inner::alias ok]]
}
