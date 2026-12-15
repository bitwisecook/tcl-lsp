namespace eval ::ScopeProbe {
    oo::class create ::ScopeProbe::Sample {
        method read {} {return sample}
    }
    set object [::ScopeProbe::Sample new]
    puts [$object missing]
}
