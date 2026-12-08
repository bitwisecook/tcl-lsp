proc show {script} {
    set ::errorCode NONE
    set code [catch {uplevel #0 $script} result]
    puts "$code <$result> <$::errorCode>"
}
proc local {body} {
    proc __local {} $body
    set ::errorCode NONE
    set code [catch __local result]
    puts "$code <$result> <$::errorCode>"
}
const c 1
show {unset c}
show {set c 2}
show {incr c}
show {append c x}
show {lappend c x}
show {array set c {}}
show {set n c; set $n 3}
show {set n c; unset $n}
local {const q 1; set q 2}
local {const q 1; unset q}
local {const q 1; incr q}
local {const q 1; lappend q x}
show {unset -nocomplain c}
