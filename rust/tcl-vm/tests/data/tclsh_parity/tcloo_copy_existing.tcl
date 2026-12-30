# The variables a copy already has when `oo::object`'s <cloned> method runs, a
# script in 8.6 and C code from 9.0, and what it does with links and traces.
if {[info commands oo::class] eq ""} {
  puts "no TclOO"
  exit
}
set ::G global
oo::class create C {
  method setup {} {
    my variable x a
    set x source
    array set a {k 1 m 2}
    namespace eval [namespace current] {upvar #0 ::G g; variable declared; variable empty; array set empty {}}
  }
  method look {} {
    set space [namespace current]
    set state {}
    foreach name {x a g declared empty own} {
      upvar 0 ${space}::$name v
      if {[array exists v]} {
        lappend state [list $name [lsort [array get v]]]
      } elseif {[info exists v]} {
        lappend state [list $name $v]
      }
    }
    lappend state [lsort [string map [list ${space}:: {}] [info vars ${space}::*]]]
  }
  method link value {set [namespace current]::g $value}
  method trace {name command} {
    foreach name $name {trace add variable [namespace current]::$name {read write} $command}
  }
}
proc attempt {label body} {
  oo::define C method <cloned> origin $body
  set code [catch {oo::copy A B} message]
  puts "$label: $code [expr {$code ? [string match {*variable is*} $message] : $message}]"
  if {!$code} {
    puts "  copy   [B look]"
    puts "  source [A look]"
    B destroy
  }
}
C create A
A setup
attempt plain {next $origin}
attempt scalar {my variable x; set x target; next $origin}
attempt array {my variable a; set a(z) 9; next $origin}
attempt array-for-scalar {my variable x; set x(q) 1; next $origin}
attempt scalar-for-array {my variable a; set a scalar; next $origin}
attempt own {my variable own; set own mine; next $origin}
attempt undefined {my variable x; next $origin}
attempt after {next $origin; my variable x; set x after}
attempt twice {next $origin; my variable x; set x changed; next $origin}
oo::define C deletemethod <cloned>
oo::copy A L
L link changed
puts "link: $::G"
proc report args {puts "  trace $args"}
A trace {x a} report
puts traces
oo::copy A T
proc refuse args {error refused}
oo::define C method <cloned> origin {
  my variable x
  trace add variable x write report
  next $origin
}
puts "write trace"
oo::copy A W
oo::define C deletemethod <cloned>
A trace x refuse
puts "refused: [catch {oo::copy A R} message] $message"
puts $::errorInfo
puts "left behind: [llength [info commands R]]"

# How the built-in reports its own arguments.
oo::class create D {export <cloned>}
D create P
D create Q
puts [catch {P <cloned>} message]$message
puts [catch {P <cloned> Q P} message]$message
puts [catch {P <cloned> nothing} message]$message
puts [P <cloned> Q]
oo::define D method <cloned> args {next {*}$args}
puts [catch {P <cloned>} message]$message
puts $::errorInfo
if {![catch {info class definition oo::object <cloned>} definition]} {
  puts [string length $definition]
}

# A copy that destroys itself, and read traces that remove what is being read.
oo::class create Vanish {
    method fill {} {
        my variable x a
        set x 1
        array set a {k 1 m 2}
    }
    method <cloned> origin {
        next $origin
        my destroy
    }
}
Vanish create vanish
vanish fill
puts "gone: [catch {oo::copy vanish vanished} result] <$result> <[info commands vanished]>"
oo::define Vanish method <cloned> origin {next $origin}
set home [info object namespace vanish]
trace add variable ${home}::spare write {apply {args {}}}
oo::copy vanish spare
set prefix [info object namespace spare]::
puts "names: [lsort [string map [list $prefix {}] [info vars ${prefix}*]]]"
proc watch {removed variable} {
    set class Vanish
    $class create $removed
    $removed fill
    set home [info object namespace $removed]
    trace add variable ${home}::$variable read [list removing ${home}]
    set code [catch {oo::copy $removed copy-$removed} result]
    puts "$variable: $code [string map [list $home HOME] $result]"
    if {$code} {
        puts [string map [list $home HOME] $::errorCode]
    }
    puts "<[info commands copy-$removed]>"
}
proc removing {home args} {unset -nocomplain ${home}::x; array unset ${home}::a k}
watch one x
watch two a(k)
proc removing {home args} {unset -nocomplain ${home}::a}
watch three a(k)
proc removing {home args} {catch {namespace delete $home}}
watch four x
