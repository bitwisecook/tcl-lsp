# A callback before a member command makes its usage message name the member.
if {[info tclversion] < 8.5} {puts none; exit}
proc T args {puts "T $args"}
proc N args {}
namespace eval E {proc one a {return $a}; namespace export *; namespace ensemble create}
interp alias {} AL {} ::E::one
interp alias {} AS {} string length
proc a x {E one}
proc b x {string length}
proc c x {AL}
proc d x {AS}
proc e x {dict get}
proc g x {string nosuch}
foreach ops {none enterstep leavestep {enterstep leavestep}} {foreach p {a b c d e g} {
 if {$ops ne "none"} {trace add execution $p $ops T}
 puts "== $ops $p"; catch {$p 1} m; puts $m
 if {$ops ne "none"} {trace remove execution $p $ops T}
}}
foreach ops {enter leave} {foreach t {::E::one ::tcl::string::length ::tcl::dict::get string E dict AL AS} {
 if {[catch {trace add execution $t $ops T}]} continue
 puts "== $ops $t"; foreach p {a b c d e} {catch {$p 1} m; puts $m}
 trace remove execution $t $ops T
}}
puts "== unrelated"; trace add execution N enter T; N; foreach p {a b c d e} {catch {$p 1} m; puts $m}
puts "== nested"
namespace ensemble create -command ::W -map {e {::E one} l {::string length}}
if {[info tclversion] > 8.5} {namespace ensemble create -command ::PP -map {l {::string length} e {::E one}} -parameters {p}}
interp alias {} AW {} W e
foreach s {{W e} {W l} AW W {PP 1 l 2} {PP 1 e} {PP 1} {eval string length} {lsort -command {string length} {a b}} {lsort -command E {a b}} {catch {string length}} {string len} {string length a b} {array size} {info exists} {uplevel 1 string length}} {
 if {[info commands [lindex $s 0]] eq {}} continue
 proc t {} $s
 foreach ops {none enterstep leavestep} {
  if {$ops ne "none"} {trace add execution t $ops T}
  puts "== $s $ops"; catch t m; puts $m; puts $::errorInfo
  if {$ops ne "none"} {trace remove execution t $ops T}
 }}
foreach n {1 2 3} {catch {string length} m; puts $m; catch {string length a b} m; puts $m}
