if {[package vcompare [info tclversion] 8.6] < 0} {
    puts legacy
} else {
    proc from_parent {mode completion} {
        interp cancel {*}$mode child canceled
        return -code $completion original
    }
    foreach mode {{} {-unwind}} {
        foreach {kind completion script} {
            nested-error error {catch {if {1} {alias}} result options}
            nested-break break {catch {if {1} {alias}} result options}
            body-continue continue {try {alias} on error {result options} {} finally {set cleanup ran}}
            handler-error error {try {error top} on error {result options} {alias} finally {set cleanup ran}}
            finally-error error {try {error top} finally {alias}}
        } {
            interp create child
            interp alias child alias {} from_parent $mode $completion
            child eval [list proc test {} "global result options cleanup; $script"]
            set code [catch {child eval test} result options]
            set state [child eval {list [info exists result] [info exists options] [info exists cleanup]}]
            puts [list $mode $kind $code $result $state [dict exists $options -during]]
            interp delete child
        }
    }
}
