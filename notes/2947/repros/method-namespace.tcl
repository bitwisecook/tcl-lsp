namespace eval ::worker {}
proc ::run {} {return global}
proc ::worker::run {} {return worker}

if {[package vcompare [info patchlevel] 8.6] < 0} {
    puts [list receiver [::run] [namespace eval ::worker {run}]]
    return
}

oo::class create Example {
    method invoke {} {
        list [run] [::run] [namespace eval ::worker {run}]
    }
}
Example create sample
proc [info object namespace sample]::run {} {return receiver}
puts [sample invoke]
