# The commands the chan ensemble's members run.
if {![catch {namespace ensemble configure chan -map} map]} {
    puts [dict get $map configure]
    puts [dict get $map names]
    puts [lsort [info commands ::tcl::chan::*]]
}
proc configured {} {chan configure stdout -blocking}
puts [catch {configured} m]:$m
puts [catch {chan configure} m]:$m
puts [catch {chan names a b} m]:$m
puts [catch {chan names stdout} m]:$m
puts [catch {chan close} m]:$m
proc ended {} {chan eof}
puts [catch {ended} m]:$m:$::errorInfo
rename fconfigure renamed
proc fconfigure args {return replaced:$args}
puts [catch {chan configure stdout -blocking} m]:$m
puts [catch {configured} m]:$m
proc emptied {} {
    eval {set x [proc set args {return replaced}]}
    info exists x
}
puts [emptied]
