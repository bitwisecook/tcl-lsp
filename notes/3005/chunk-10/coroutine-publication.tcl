set body_started no
proc pause {} {
    set ::body_started yes
    yield paused
}
set code [catch {coroutine ::ghost::resume pause} result]
puts [list missing_holder $code $result $body_started [namespace exists ::ghost]]
