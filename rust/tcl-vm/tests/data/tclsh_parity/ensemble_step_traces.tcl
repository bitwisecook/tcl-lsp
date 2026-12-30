# An ensemble calls its member command by name, which step and own traces see.
if {[info tclversion] < 8.5} {proc body x {string length $x}; proc T args {puts $args}; trace add execution body {enterstep leavestep} T; body abc; exit}
proc T args {puts "T $args"}
proc my_sub {a} {return "s$a"}
namespace eval E {proc one a {string toupper $a}; proc two {} {error bad}; namespace export *; catch {namespace ensemble create}}
catch {namespace ensemble create -command ::M -map {len {::string length} low {string tolower} deep {::E one} p {::my_sub 1}}}
catch {namespace ensemble create -command ::U -map {a ::my_sub} -unknown ::unk}
proc unk {ens sub args} {return [list ::my_sub]}
interp alias {} AL {} string length
interp alias {} AE {} E one
proc body0 x {return [string length $x]}
proc body1 x {E one $x}
proc body2 x {M len $x; M low $x; M deep $x}
proc body3 x {M p}
proc body4 x {catch {E two}; catch {E nosuch}; catch {string nosuch}; catch {string length}}
proc body5 x {U zzz $x}
proc body6 x {AL $x; AE $x}
proc body7 x {dict set d a 1; dict get $d a; array set q {a 1}; array size q; info exists x; info level; namespace current; string is integer 3; file join a b; binary format c 1; string map {a b} abc}
proc body8 x {eval {string length abc}; set c string; $c length abc; uplevel 0 {string length abc}}
foreach ops {enterstep leavestep {enterstep leavestep}} {foreach b {0 1 2 3 4 5 6 7 8} {
 puts "== $ops $b"; trace add execution body$b $ops T; catch {body$b Abc} m; puts "-> $m"; trace remove execution body$b $ops T}}
puts "== direct"
trace add execution string {enter leave} T; string length abc; trace remove execution string {enter leave} T
trace add execution string {enterstep leavestep} T; string length abc; trace remove execution string {enterstep leavestep} T
catch {trace add execution ::tcl::string::length {enter leave} T; string length abc; body0 abc; trace remove execution ::tcl::string::length {enter leave} T}
trace add execution E {enter leave enterstep leavestep} T; E one a
trace remove execution E {enter leave enterstep leavestep} T
trace add execution E::one {enter leave} T; E one a; body1 b
