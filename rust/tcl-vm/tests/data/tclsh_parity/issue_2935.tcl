# #2935: Share variable miss classification across runtimes [closed/completed]
proc t script {
    global errorCode
    set errorCode NONE
    set code [catch {uplevel 1 $script} msg]
    puts "$script => $code $msg / $errorCode"
}
set s 1; array set a {k v}; namespace eval ns {variable declared}
foreach v {nosuch nosuch(x) s(x) a a(zz) a() ::nosuch ::no::such ::no::such(x) ns::declared ns::nosuch {odd name} "" ()} {
    t [list set $v]; t [list incr $v]; t [list append $v]; t [list lappend $v]; t [list unset $v]
    t [list array get $v]; t [list array size $v]; t [list array exists $v]; t [list info exists $v]
    t [list expr \$[list $v]]; t [list lindex \$$v]
}
array set a {k v}; set s 1
proc local {} {
    t {set nosuch}; t {set nosuch(1)}; t {unset nosuch}; t {set ::nope}
    set l 1; t {set l(x)}; t {unset l(x)}; array set m {a 1}; t {set m}; t {set m(b)}; t {unset m(b)}
    upvar 0 gone link; t {set link}; t {unset link}; global gone2; t {set gone2}; t {set gone2(x)}
}
local
proc rd args {error "read refused"}; proc wr args {error "write refused"}
set tr 1; trace variable tr r rd; t {set tr}; t {incr tr}; t {append tr x}
set tw 1; trace variable tw w wr; t {set tw 2}; t {incr tw}; t {lappend tw 3}; t {set tw}
array set ta {x 1}; trace variable ta(x) r rd; t {set ta(x)}; t {set ta(y)}; t {array get ta}
proc un args {global tu; unset tu}; set tu 1; trace variable tu r un; t {set tu}; t {set tu}
