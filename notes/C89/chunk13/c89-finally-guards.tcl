proc observe {label script} {
    set ::ran_finally 0
    set status [catch $script result options]
    set during {}
    if {[dict exists $options -during -errorcode]} {
        set during [dict get $options -during -errorcode]
    }
    set error_code {}
    if {[dict exists $options -errorcode]} {set error_code [dict get $options -errorcode]}
    puts [list $label $status $result $::ran_finally $error_code $during]
}
set malformed "message \{options"
observe malformed_on {
    try {error body {} {BODY CODE}} on error $::malformed {error handler} finally {
        set ::ran_finally 1
        error cleanup {} {FINAL CODE}
    }
}
observe malformed_trap {
    try {error body {} {BODY CODE}} trap BODY $::malformed {error handler} finally {
        set ::ran_finally 1
        error cleanup {} {FINAL CODE}
    }
}
observe finally_ok {
    try {error body {} {BODY CODE}} finally { set ::ran_finally 1 }
}
observe finally_error {
    try {error body {} {BODY CODE}} finally { set ::ran_finally 1; error cleanup {} {FINAL CODE} }
}
