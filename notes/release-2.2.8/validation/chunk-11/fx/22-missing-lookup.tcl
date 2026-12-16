proc t {label script} {
    set rc [catch {uplevel 1 $script} r]
    if {$rc} {puts "$label rc=$rc r=[list $r] ec=[list $::errorCode]"} else {puts "$label rc=0 r=[list $r]"}
}
# C creates and discards a transient element entry on a failed element lookup,
# which invalidates every active search on the array.
array set a {x 1}
set s [array startsearch a]
t read-missing {set a(nope)}
t after-read {array nextelement a $s}
array set b {x 1}
set s [array startsearch b]
t info-exists-missing {info exists b(nope)}
t after-info {array nextelement b $s}
array set c {x 1}
set s [array startsearch c]
t unset-missing {unset c(nope)}
t after-unset {array nextelement c $s}
