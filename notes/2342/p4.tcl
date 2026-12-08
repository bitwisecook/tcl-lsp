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
set s 1
show {append s(k) x}
show {lappend s(k) x}
show {incr s(k)}
show {set s(k) 1}
local {set q 1; append q(k) x}
local {set q 1; lappend q(k) x}
local {set q 1; incr q(k)}
local {set q 1; set q(k) 1}
local {set q 1; set n q(k); set $n 1}
local {set q 1; set n q(k); set $n}
local {set q 1; set n q; set ${n}(k) 1}
show {array set s {}}
show {array set s {a 1}}
local {set q 1; array set q {}}
local {set q 1; array set q {a 1}}
show {set n s; array set $n {}}
