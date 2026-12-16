proc t {label script} {
    set rc [catch {uplevel 1 $script} r]
    if {$rc} {puts "$label rc=$rc r=[list $r] ec=[list $::errorCode]"} else {puts "$label rc=0 r=[list $r]"}
}
namespace eval ns { variable arr; array set arr {a 1 b 2} }
t q {set s [array startsearch ::ns::arr]}
t q-n {array nextelement ::ns::arr $s}
t q-unq {namespace eval ns [list array nextelement arr $s]}
t q-rel {array nextelement ns::arr $s}
t inside {set s2 [namespace eval ns {array startsearch arr}]}
t inside-n {namespace eval ns [list array nextelement arr $s2]}
t inside-full {array nextelement ::ns::arr $s2}
proc ns::p {} { variable arr; set s [array startsearch arr]; list $s [array nextelement arr $s] [array nextelement arr $s] [array nextelement arr $s] [array anymore arr $s] }
t nsproc {ns::p}
t gq {array set ::glob {x 1}; set s3 [array startsearch ::glob]}
t gq-plain {array nextelement glob $s3}
