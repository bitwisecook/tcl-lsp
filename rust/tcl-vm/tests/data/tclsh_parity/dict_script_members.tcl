# The dict members that run a script, compiled or run, while other members change.
if {[info commands dict] eq ""} {proc dict args {error "no dict"}}
set m [expr {[catch {namespace ensemble configure dict -map} m] ? {} : $m}]
proc a {} {dict fo {k v} {a 1} {
  nosuch}}
proc b {} {set d {a 1}; dict up d a z {
  nosuch}; set d}
proc c {} {set d {a 1}; dict wi d a {
  nosuch}}
proc d {} {dict se d a 1; dict inc d a; dict app d a x; dict lap d b 1; dict uns d a; set d}
proc e {} {dict ma {k v} {a 1} {
  nosuch}}
proc f {} {dict u d a}
proc g {} {dict s d a}
proc go {} {foreach p {a b c d e f g} {puts [list $p [catch $p r] $r]; puts $::errorInfo}}
go
foreach member {set for with} {
  catch {namespace ensemble configure dict -map [dict replace $m $member ::list]}
  puts "--- $member"; go
}
catch {namespace ensemble configure dict -map [dict replace $m fob ::list]}
puts "--- fob"; go
catch {namespace ensemble configure dict -map $m -prefixes 0}
puts "--- exact"; go
catch {namespace ensemble configure dict -prefixes 1 -subcommands {for with}}
puts "--- subcommands"; go
catch {namespace ensemble configure dict -map $m -subcommands {}}
proc a {} {set d {a 1}; dict with d {
  nosuch}}
proc b {} {set d {a 1}; dict with d {break}}
proc c {} {foreach x {1 2} {set d {a 1}; dict with d {break}}; set x}
proc e {} {foreach x {1 2} {set d {a 1}; dict with d {continue}}; set x}
proc f {} {set d {a 1}; dict with d {return z}; return y}
proc g {} {set d {a {b 1}}; dict with d a {error q}}
proc i {} {set d {a 1}; dict update d a z {
  nosuch}}
proc j {} {set d {a 1}; dict update d a z {error q}}
foreach p {a b c e f g i j} {puts [list $p [catch $p m] $m]; puts $errorInfo}
proc k {n} {set d {a 1}; dict update d a $n {
  nosuch}}
proc l {} {set d {a 1}; set s "\nnosuch"; dict with d $s}
proc l2 {} {set d {a 1}; set s "\nnosuch"; dict update d a z $s}
proc m {} {global d; set d {a 1}; dict with ::d {

  nosuch}}
proc o {} {global d; set d {a 1}; dict update ::d a z {

  nosuch}}
foreach p {{k z} l l2 m o} {puts [list $p [catch $p m] $m]; puts $errorInfo}
set d {a 1}
catch {dict with d {
  nosuch}}
puts $errorInfo
catch {dict update d a z {
  nosuch}}
puts $errorInfo
eval {catch {dict with d {error q}}}
puts $errorInfo
set errorCode NONE
proc t s {set c [catch {uplevel #0 $s} m]; puts [list $s $c $m $::errorCode]; set ::errorCode NONE}
proc shared {op x} {list $op $x}
namespace eval e {proc value x {}; namespace export *; catch {namespace ensemble create -map {mapped {::shared value} plain ::e::value}}}
t {e mapped}; t {e plain}; t {e mapped 1}; t {e plain 1 2}
interp alias {} al {} ::shared
interp alias {} al2 {} ::shared q
t al; t {al 1}; t {al2}; t {al2 1 2}
namespace eval e2 {catch {namespace ensemble create -map {m ::al n ::al2}}}
t {e2 m}; t {e2 n}; t {e2 n 1 2}
catch {
  set m [namespace ensemble configure dict -map]
  namespace ensemble configure dict -map [dict replace $m set ::shared]
}
proc f1 {} {dict for {a b} {1 2} {
   nosuch}}
proc f2 {} {dict fo {a b} {1 2} {
   nosuch}}
proc f3 {} {dict map {a b} {1 2} {
   nosuch}}
proc f4 {} {set d {a 1}; dict update d a z {
   nosuch}}
proc f5 {} {set d {a 1}; dict with d {
   nosuch}}
proc f6 {} {dict set d 1}
proc f7 {} {dict get {a 1} b}
proc f8 {} {dict exists {a 1}}
foreach f {f1 f2 f3 f4 f5 f6 f7 f8} {t $f; puts $errorInfo}
