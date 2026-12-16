if {[package vcompare [info tclversion] 8.6] < 0} {
    puts legacy
} else {
    proc respond_parent {child mode completion} {
        interp cancel {*}$mode $child canceled
        switch -- $completion {
            error {return -errorcode {PARENT ORIGINAL} -code error original}
            return {return -code return original}
            custom {return -code 7 original}
            ok {return original}
        }
    }

    foreach mode {{} {-unwind}} {
        foreach {handler completions} {bare {ok error} inline {ok error return custom} dynamic {ok error return custom} try {ok error}} {
            foreach completion $completions {
                set child [interp create]
                interp alias $child from_parent {} respond_parent $child $mode $completion
                $child eval {set seen no}
                set script [dict get {
                    bare {from_parent}
                    inline {set status [catch {from_parent} result opts]; set seen yes; list $status $result [dict get $opts -code] [dict get $opts -level] [expr {$status == 1 ? [dict get $opts -errorcode] : {}}]}
                    dynamic {set body from_parent; set status [catch $body result opts]; set seen yes; list $status $result [dict get $opts -code] [dict get $opts -level] [expr {$status == 1 ? [dict get $opts -errorcode] : {}}]}
                    try {try {from_parent} on error {result opts} {set seen yes; list $result [dict get $opts -errorcode]}}
                } $handler]
                set status [catch {$child eval $script} result opts]
                puts [list $mode $handler $completion $status $result [expr {$status == 1 ? [dict get $opts -errorcode] : {}}] [catch {$child eval {set seen}} after] $after]
                interp delete $child
            }
        }
    }
}
