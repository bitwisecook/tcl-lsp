# `array names` search modes, `-regexp` among them (#3258).
array set a {k 1 kk 2 {[k]} 3}
foreach s {{array names a -exact k} {array names a -ex k} {array names a -glob k*} {array names a -regexp ^k$} {array names a -regexp k} {array names a -bad k} {array names a {} k} {array names a -exact} {array names nosuch -bad k} {array names a -regexp (} {array names a -regexp k x} {array names} {array names nosuch -regexp k} {array names nosuch -regexp (}} { set errorCode N; puts "$s: [catch $s r]"; catch {puts [lsort $r]}; puts $::errorCode }
