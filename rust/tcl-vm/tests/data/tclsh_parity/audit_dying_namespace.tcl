# #3005: commands made in a namespace while it is deleted.
namespace eval ::h {proc p {} {}}
proc tr args {
  puts [catch {interp alias {} ::h::al {} list hi} r]:$r
  puts [catch {::h::al} r]:$r
  proc ::tmpx {} {return X}
  puts [catch {rename ::tmpx ::h::mv} r]:$r
  puts [catch {::h::mv} r]:$r
}
trace add command ::h::p delete tr
namespace delete ::h
puts [namespace exists ::h]
puts [info commands ::h::*]
