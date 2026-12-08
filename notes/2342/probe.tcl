proc t {label script} {
    set code [catch {uplevel #0 $script} m]
    puts "$label: [list $m] [list $::errorCode]"
}
proc p {label body} {
    proc __p {} $body
    set code [catch {__p} m]
    puts "$label: [list $m] [list $::errorCode]"
}
set s 1
array set a {k 1}
t read-missing {set nosuch}
t read-missing-subst {puts $nosuch}
t read-array-as-scalar {set a}
t read-missing-elem {set a(z)}
t read-elem-of-scalar {set s(k)}
t read-elem-of-missing {set nosuch(k)}
t write-scalar-to-array {set a 1}
t write-elem-to-scalar {set s(k) 1}
t unset-missing {unset nosuch}
t unset-missing-elem {unset a(z)}
t unset-elem-of-scalar {unset s(k)}
t incr-array {incr a}
t append-array {append a x}
t lappend-elem-scalar {lappend s(k) x}
t ns-missing {set ::nons::v}
t ns-write-missing {set ::nons::v 1}
p proc-read-missing {set nosuch}
p proc-read-array {array set q {}; set q}
p proc-write-scalar-to-array {array set q {}; set q 1}
p proc-unset-missing {unset nosuch}
p proc-elem-of-scalar {set q 1; set q(k)}
