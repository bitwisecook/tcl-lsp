namespace eval ::app {
    oo::class create Base {method who {} {namespace current}; method h {} {helper}}
    oo::class create Kid {superclass Base; method k {} {return k}}
    proc helper {} {return H}
    set o [Kid new]; puts [$o k]
}
::app::Kid create ::app::kk
puts [::app::kk k]
