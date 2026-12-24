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

    set saved [namespace ensemble configure ::dict -map]
    namespace ensemble configure ::dict -map [dict replace $saved \
        fixed {::tcl::dict::set entry} mapped ::tcl::dict::set]
    # Resolve the Tcl 8.5 catch form after the legacy guard.
    set catch_command catch
    set code [$catch_command {dict fixed} message options]
    puts [list fixed_arity $code $message [dict get $options -errorcode]]
    puts [list fixed_value [dict fixed key value]]
    set code [$catch_command {dict mapped} message options]
    puts [list mapped_arity $code $message [dict get $options -errorcode]]
    namespace ensemble configure ::dict -map $saved

    if {[package vcompare [info patchlevel] 8.6] >= 0} {
        namespace ensemble configure ::dict -parameters {varName}
        set code [$catch_command {dict entry set} message options]
        namespace ensemble configure ::dict -parameters {}
        puts [list parameter_arity $code $message [dict get $options -errorcode]]
    }
}
