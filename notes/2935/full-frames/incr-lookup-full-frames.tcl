set scalar 1
foreach input {scalar(index) nowhere::v} {
    set ::errorCode NONE
    set rc [catch {incr $input} result]
    puts [list $input $rc $result $::errorCode $::errorInfo]
}
