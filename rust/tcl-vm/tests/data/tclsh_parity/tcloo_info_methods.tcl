# What `info class` and `info object` report about one method, and the errors
# of their operands.
if {[info commands oo::class] eq ""} {
  puts "no TclOO"
  exit
}
oo::class create Base {
  constructor {q {r 1}} {set ::made $q}
  destructor {set ::gone 1}
  method shown {a {b 2} args} {return $a}
  method Hidden {} {}
  method both {} {}
  forward ahead list 1 2
  export Hidden
  unexport both
}
oo::class create Derived {superclass Base; export eval}
Derived create object 1
oo::objdefine object {
  method own x {return $x}
  forward toward list
}
proc ask args {
  set code [catch {info {*}$args} result]
  puts "$args: $code [regsub -all {Obj\d+} $result ObjN][expr {$code ? " <$::errorCode>" : {}}]"
}
foreach query {definition forward methodtype} {
  foreach name {shown Hidden both ahead own toward nosuch eval <cloned>} {
    ask class $query Base $name
    ask object $query object $name
  }
}
foreach name {destroy eval variable varname unknown <cloned>} {ask class methodtype oo::object $name}
foreach name {create createWithNamespace new destroy} {
  ask class methodtype oo::class $name
  ask class definition oo::class $name
  ask class forward oo::class $name
}
foreach name {shown Hidden both ahead own nosuch eval destroy variable <cloned> unknown create} {
  ask class call Derived $name
  ask object call object $name
  ask object call Derived $name
}
ask class constructor Base
ask class destructor Base
ask class constructor oo::object
ask class constructor oo::class
ask class destructor oo::class
foreach member {call constructor definition destructor filters forward instances methods methodtype mixins subclasses superclasses variables} {
  ask class $member
  ask class $member object x
  ask class $member nosuch x
  ask class $member Base x y
}
foreach member {call class definition filters forward isa methods methodtype mixins namespace variables vars} {
  ask object $member
  ask object $member nosuch x
  ask object $member object x y
}
ask object class object Base
ask object class object object
ask object class object ::object
ask object class object nosuch
ask object class object oo::class
if {[package vsatisfies [info patchlevel] 9.0]} {
  oo::define Base private method secret {} {}
  ask class methodtype Base secret
  ask class call Base secret
  ask class methodtype oo::class <cloned>
  ask object creationid
  ask object creationid object x
  ask class definitionnamespace
  ask class definitionnamespace Base -class x
  ask class properties
  ask object properties
  oo::configurable create Property {property z}
  ask class methodtype Property <ReadProp-z>
  ask class methodtype Property <WriteProp-z>
  ask class definition Property <ReadProp-z>
}
