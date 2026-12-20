if {[llength [info commands dict]] == 0} {
    puts legacy
} else {
    interp alias {} fixed_target {} ::tcl::dict::set entry
    interp alias {} plain_target {} ::tcl::dict::set
    interp alias {} forwarded_target {} ::fixed_target
    interp alias {} bound_by_wrapper {} ::plain_target entry
    interp alias {} direct_get {} ::tcl::dict::get
    interp alias {} mapped_eval {} ::eval
    set saved [namespace ensemble configure ::dict -map]
    namespace ensemble configure ::dict -map [dict replace $saved \
        fixed ::fixed_target plain ::plain_target forwarded ::forwarded_target \
        wrapper ::bound_by_wrapper reading ::direct_get evaluating ::mapped_eval]
    foreach {label call} {
        fixed {dict fixed}
        plain {dict plain}
        forwarded {dict forwarded}
        wrapper {dict wrapper}
        reading {dict reading}
        evaluating {dict evaluating {::tcl::dict::get}}
        passed {dict fixed key value}
        direct {::fixed_target}
        direct_plain {::plain_target}
    } {
        set code [catch $call message options]
        if {$code != 0} {
            puts [list $label $code $message [dict get $options -errorcode]]
        } else {
            puts [list $label $code $message]
        }
    }
    namespace ensemble configure ::dict -map $saved
}
