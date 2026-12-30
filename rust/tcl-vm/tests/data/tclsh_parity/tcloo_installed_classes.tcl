# The classes that TclOO brings, as each release has them.
if {[info commands ::oo::class] eq ""} {
    puts "no TclOO"
    exit
}
foreach c {object class Slot abstract configurable singleton SingletonInstance configuresupport::configurable} {
  if {![llength [info commands ::oo::$c]]} {puts "$c none"; continue}
  foreach q {instances subclasses superclasses mixins methods {methods -all} {methods -private} {methods -all -private} constructor destructor} {
    puts "$c $q: [catch {lsort [info class [lindex $q 0] ::oo::$c {*}[lrange $q 1 end]]} m] $m"
  }
  puts "$c object: [info object class ::oo::$c] [lsort [info object methods ::oo::$c -all]] / [info object mixins ::oo::$c]"
}
