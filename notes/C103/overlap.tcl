proc run {label fail} {
    set rc [catch {source suspended-source-body.tcl} msg]
    puts [list source-ended $label $rc $msg [info script]]
}
info script original
puts [list yielded [coroutine c1 run one 0] [info script]]
info script between
puts [list yielded [coroutine c2 run two 1] [info script]]
info script caller
c1
puts [list after-c1 [info script]]
c2
puts [list after-c2 [info script]]
