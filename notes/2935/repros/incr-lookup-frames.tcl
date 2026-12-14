set scalar 1
foreach input {scalar(index) nowhere::v} {
    set ::errorCode NONE
    set rc [catch {incr $input} result]
    set detail [lindex [split $::errorInfo \n] 1]
    puts [list $input $rc $result $::errorCode [string trim $detail]]
}
