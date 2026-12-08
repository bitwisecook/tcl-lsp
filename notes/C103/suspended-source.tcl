proc run {label fail} {
    set rc [catch {source suspended-source-body.tcl} msg]
    puts [list source-ended $label $rc $msg [info script]]
}
info script parent
puts [list yielded [coroutine c1 run normal 0] [info script]]
info script caller-first
c1
puts [list restored-normal [info script]]
info script parent-error
puts [list yielded [coroutine c2 run error 1] [info script]]
info script caller-second
c2
puts [list restored-error [info script]]
