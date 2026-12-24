if {[package vcompare [info tclversion] 8.6] < 0} {
    puts legacy
} else {
    proc cancel_parent {} {
        interp cancel -unwind child canceled
        error original
    }
    foreach script {
        {try {from_parent} on error {result options} {set handler ran} finally {set cleanup ran}}
        {try {interp cancel -unwind} on error {result options} {set handler ran} finally {set cleanup ran}}
        {catch {from_parent} result options; set handler ran}
        {catch {interp cancel -unwind} result options; set handler ran}
    } {
        interp create child
        interp alias child from_parent {} cancel_parent
        set code [catch {child eval $script} result options]
        puts [list $code $result [dict get $options -errorcode] [dict exists $options -during] [child eval {list [info exists result] [info exists options] [info exists handler] [info exists cleanup]}]]
        interp delete child
    }
}
