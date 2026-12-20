if {[llength [info commands dict]] == 0} {
    puts legacy
} else {
    interp alias {} plain_dict_target {} ::tcl::dict::set
    namespace eval ::probe {
        namespace ensemble create -command ::probe::ordinary -map {mapped ::plain_dict_target}
    }
    foreach {label call} {
        direct {::plain_dict_target}
        ordinary {::probe::ordinary mapped}
    } {
        set code [catch $call message options]
        puts [list $label $code $message [dict get $options -errorcode]]
    }
}
