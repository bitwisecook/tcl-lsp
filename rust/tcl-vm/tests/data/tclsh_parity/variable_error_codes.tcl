# The error code each release sets when a variable read, write or unset
# fails: a failed lookup by name, a failed access and a compiled local each
# set their own (#2342).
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
array set a {k 1}
set cmd set
show {set nosuch}
show {puts $nosuch}
show {set {my var}}
show {set a}
show {set a(z)}
show {set s(k)}
show {set nosuch(k)}
show {$cmd nosuch}
show {$cmd a(z)}
show {set n nosuch; set $n}
show {expr {$nosuch + 1}}
show {set a 1}
show {set s(k) 1}
show {unset nosuch}
show {unset a(z)}
show {unset s(k)}
show {unset nosuch(k)}
show {incr a}
show {append a x}
show {lappend s(k) x}
show {append s(k) x}
show {incr s(k)}
show {set ::nons::v}
show {set ::nons::v 1}
show {set ::nons::v(k) 1}
local {set nosuch}
local {array set q {}; set q}
local {array set q {k 1}; set q(z)}
local {array set q {}; set q 1}
local {set q 1; set q(k)}
local {set q 1; set q(k) 2}
local {set q 1; lappend q(k) x}
local {set q 1; append q(k) x}
local {set q 1; incr q(k)}
local {set q 1; set n q(k); set $n 1}
local {set q 1; set n q(k); set $n}
local {set nosuch(k)}
local {unset nosuch}
local {array set q {k 1}; unset q(z)}
local {set q 1; unset q(k)}
local {unset nosuch(k)}
local {set n nosuch; set $n}
local {set q 1; unset q; set n q; set $n}
local {global g; set g}
local {upvar #0 ghost g; set g}
local {set ::nons::v}
local {string length $nosuch}
array set arr {k 1}
show {array set arr(k) {a 1}}
show {array set {my x(k)} {a 1}}
show {array set s {}}
show {array set s {a 1}}
local {set q 1; array set q {}}
proc fail {code args} {error STOP {} $code}
set tv 1
trace add variable tv read {fail MYCODE}
show {incr tv}
show {lappend tv x}
show {set tv}
trace add variable a read {fail NONE}
show {incr a(k)}
show {lappend a(k) x}
local {set q 1; trace add variable q read {fail MYCODE}; incr q}
show {subst {$nosuch}}
array set b {k 1}
show {subst {$b(z)}}
catch {const c 1}
show {unset c}
show {set c 2}
show {incr c}
local {const q 1; incr q}
