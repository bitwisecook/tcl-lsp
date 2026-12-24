namespace eval ns {
    variable kind
    array set kind {}
}
proc ns::put {name v} {
    variable kind
    switch -exact -- $kind($name) {
        0 {error bad}
        default {
            # nothing
        }
    }
    return ok
}
set ns::kind(q) 0
puts [catch {ns::put q a} m]:$m
