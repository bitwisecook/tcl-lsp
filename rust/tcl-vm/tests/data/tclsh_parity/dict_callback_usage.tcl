if {[llength [info commands dict]] == 0} {
    puts legacy
} else {
    foreach {label body} {
        read {dict get}
        write {dict incr entry}
        qualified {::tcl::dict::get}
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
    set code [catch {dict for} message]
    puts [list outer $code $message]
}
