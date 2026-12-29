# The encodings each release names, the ones `encoding system` takes, and Tcl
# 8's `identity` (#2997).
set user [encoding system]
encoding system utf-8
set dir /tmp
foreach name {TMPDIR TEMP} {
    if {[info exists env($name)]} {set dir $env($name)}
}
set idf [file join $dir encoding_names_[expr {int(rand()*1e9)}]-[clock clicks].dat]
puts [lsort [encoding names]]
foreach s [list abc caf\u00e9 \u20ac [encoding convertfrom utf-8 [binary format H* f09f9880]] a\u0000b] {
 if {[catch {encoding convertto identity $s} r]} {puts E:$r; continue}
 binary scan $r H* h; puts "to $h"}
foreach h {616263 636166c3a9 80e9 c0 e282 eda0bd c080} { catch {encoding convertfrom identity [binary format H* $h]} r; set o {}; foreach c [split $r {}] {append o [format %x. [scan $c %c]]}; puts "from $h $o [string length $r]"}
puts [catch {encoding system identity} r]$r[encoding system]; encoding system utf-8
set f [open $idf w]; catch {fconfigure $f -encoding identity} r; puts [fconfigure $f -encoding]; puts $f "caf\u00e9\u20ac"; close $f
set f [open $idf]; fconfigure $f -translation binary; binary scan [read $f] H* h; puts $h; seek $f 0; catch {fconfigure $f -encoding identity};  set o {}; foreach c [split [read $f] {}] {append o [format %x. [scan $c %c]]}; puts $o
close $f
file delete $idf
foreach name {cp1252 iso8859-2 koi8-r} {
    set old [encoding system]
    puts "$name [catch {encoding system $name} r] $r [encoding system]"
    catch {encoding system $old}
}
puts [expr {![catch {encoding user} now] && ![string compare $now $user]}]
foreach words {profiles {user x} {profiles x} d zz {system bogus} {system unicode}} {
    set code [catch {eval encoding $words} result]
    if {![string compare $words d] && !$code} {set result {}}
    puts [list $words $code $result [encoding system]]
}
