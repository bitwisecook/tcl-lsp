# #3622: the numbers of the stock classes, and the commands of each release.
if {[info commands oo::class] eq ""} {
  puts "no TclOO"
  exit
}
foreach c {oo::object oo::class oo::abstract oo::singleton oo::SingletonInstance oo::Slot oo::configurable oo::configuresupport::configurable} {
 if {[catch {puts "$c [info object namespace $c] [info object creationid $c]"} m]} {puts "$c $m"}
}
puts [set o [oo::object new]]
puts [info object creationid $o]
oo::class create A
puts "[info object namespace A] [info object creationid A] [oo::object new]"
puts [info class instances oo::class]
foreach ns {oo oo::define oo::objdefine oo::Helpers oo::configuresupport} {puts [lsort [info commands ::${ns}::*]]}
