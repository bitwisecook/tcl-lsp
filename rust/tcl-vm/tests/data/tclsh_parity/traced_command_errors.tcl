# The error of a traced command, and the text that names the command
proc bad {} {return -code error -errorinfo info oops}
proc bae {} {error oops}
proc t2 args {}
proc s1 {} {catch bad m o; puts [dict get $o -errorinfo]}
proc s2 {} {catch {bad} m o; puts [dict get $o -errorinfo]}
proc s3 {} {bad ; list}
proc s4 {} {bad
}
proc s5 {} { set x [bad ] }
proc s6 {} { catch bad; puts $::errorInfo}
proc s7 {} { catch "bad" m o; puts $::errorInfo}
proc s8 {} { catch {bad } m o; puts $::errorInfo}
proc s9 {} { catch bae m o; puts $::errorInfo}
proc s10 {} { catch bae   m o; puts $::errorInfo}
proc s11 {} { if 1 bad ; list}
proc all {} {
foreach s {s1 s2 s3 s4 s5 s6 s7 s8 s9 s10 s11} {
 puts "-- $s"
 if {[catch $s m]} {puts $::errorInfo}
}}
all
foreach op {leave enter} {
puts "=== $op"
trace add execution bad $op t2
trace add execution bae $op t2
all
trace remove execution bad $op t2
trace remove execution bae $op t2
}
proc t2 args {}
proc trace_of info {regsub -all {line \d+} $info {line N} info; return $info}
proc t3 args {puts "T:[trace_of $::errorInfo]|$::errorCode"}
proc a {} {return -code error -errorinfo info -errorcode EC oops}
proc b {} {return -code error oops}
proc c {} {error oops inf cod}
proc d {} {error oops}
foreach p {a b c d} { foreach t {t2 t3} {
trace add execution $p leave $t
set errorInfo zz
catch $p; puts "$p $t [trace_of $errorInfo] $errorCode"
trace remove execution $p leave $t}}
