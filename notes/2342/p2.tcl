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
set cmd set
t dyn-set-missing {$cmd nosuch}
t dyn-set-arr {$cmd a}
t dyn-set-elem {$cmd a(z)}
t dyn-set-elem-scalar {$cmd s(k)}
t dyn-unset-missing {[string trim unset] nosuch}
t dyn-unset-elem {[string trim unset] a(z)}
t subst-missing {subst {$nosuch}}
t subst-elem {subst {$a(z)}}
t expr-missing {expr {$nosuch}}
t spaced {set {my var}}
t spaced-elem {set {my var}(k)}
t unset-elem-of-missing {unset nosuch(k)}
t write-elem-of-missing-ns {set ::nons::v(k) 1}
t name-dyn {set n nosuch; set $n}
p proc-read-missing-elem {array set q {k 1}; set q(z)}
p proc-unset-missing-elem {array set q {k 1}; unset q(z)}
p proc-unset-elem-scalar {set q 1; unset q(k)}
p proc-read-elem-of-missing {set nosuch(k)}
p proc-unset-elem-of-missing {unset nosuch(k)}
p proc-write-elem-scalar {set q 1; set q(k) 2}
p proc-dyn-read {set n nosuch; set $n}
p proc-dyn-read-local {set q 1; unset q; set n q; set $n}
p proc-global-missing {global g; set g}
p proc-upvar-missing {upvar #0 nosuch g; set g}
p proc-incr-missing {incr nosuch}
p proc-incr-array {array set q {}; incr q}
p proc-append-array {array set q {}; append q x}
p proc-lappend-array {array set q {}; lappend q x}
p proc-elem-scalar-incr {set q 1; incr q(k)}
p proc-subst {subst {$nosuch}}
p proc-expr {expr {$nosuch}}
p proc-str {string length $nosuch}
p proc-ns {set ::nons::v}
p proc-dict {dict get $nosuch a}
p proc-dictset {array set q {}; dict set q a 1}
p proc-lappend-elem-scalar {set q 1; lappend q(k) x}
t incr-missing {incr nosuch_i}
t incr-elem-scalar {incr s(k)}
t lappend-array {lappend a x}
t dict-set-array {dict set a x 1}
t dict-append-array {dict append a x 1}
t dict-incr-missing-arr {dict incr a x}
t dict-unset-missing {dict unset nosuch x}
t dict-get-missing {dict get $nosuch x}
t array-set-scalar {array set s {a 1}}
t info-missing {info exists nosuch}
t trace-read-err {trace add variable tv read {error boom};set tv 1; set tv}
t read-elem-of-array-whole {set a}
t namespace-upvar-missing {namespace upvar ::nons v l}
t constant-unset {const c1 1; unset c1}
t constant-set {const c2 1; set c2 2}
t constant-arr {const c3 1; set c3(k) 2}
