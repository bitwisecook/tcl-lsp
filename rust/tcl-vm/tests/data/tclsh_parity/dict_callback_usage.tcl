if {[llength [info commands dict]] == 0} {
    puts legacy
} else {
    foreach {label body} {
        read {dict get}
        write {dict incr entry}
        qualified {::tcl::dict::get}
        same_member {::tcl::dict::for}
        usage_text {error {wrong # args: should be "::tcl::dict::for custom text"} {} CUSTOM}
    } {
        set code [catch {dict for {key value} {a 1} $body} message options]
        puts [list $label $code $message [dict get $options -errorcode]]
    }
    set code [catch {dict filter {a 1} script {key value} {dict get}} message]
    puts [list filter $code $message]
    proc iterate {} {
        dict for {key value} {a 1} {dict get}
    }
    set code [catch iterate message]
    puts [list compiled $code $message]
    proc observe_dict_usage {args} {
        set code [catch {dict get} message]
        puts [list [lindex $args end] $code $message]
    }
    trace add execution ::tcl::dict::for {enter leave} observe_dict_usage
    set subcommand for
    set code [catch {dict $subcommand {key value} {a 1} {}} message]
    trace remove execution ::tcl::dict::for {enter leave} observe_dict_usage
    puts [list traced_outer $code $message]
    set code [catch {dict for} message]
    puts [list outer $code $message]
}
