# Where `info frame` places the bodies, substitutions and expressions a file
# and its procedures run (#3008).
# A script read from standard input has no file to place its commands in.
if {[info script] eq "" || [catch {info frame}]} {puts skipped; exit}
proc wr {} {set n [info frame]; for {set i 1} {$i<=$n} {incr i} {set d [info frame $i]; catch {dict set d file [file tail [dict get $d file]]}; puts "$i $d"}}
catch {wr}
puts --
if 1 {wr}
puts --
while 1 {wr; break}
puts --
for {} 1 {} {wr; break}
puts --
foreach a 1 {wr}
puts --
switch a a {wr}
puts --
switch a {
  a {wr}
}
puts --
catch {
   if 1 {
      wr
   }
}
puts --
eval {wr}
puts --
namespace eval a {::wr}
puts --
uplevel #0 {wr}
puts --
time {wr}
puts --
dict for {a b} {1 2} {wr}
puts --
if {[wr] eq ""} {wr}
puts --
proc a {} {
  uplevel 1 {wr}
}
a
puts --
proc b {} {
  eval {wr}
}
b
puts --
proc c {} {
  uplevel 1 {
     wr
  }
  puts --
  uplevel 1 {
     wr
  }
}
c
puts --
proc d {} {
  time {
    wr
  }
  namespace eval foo {
     ::wr
  }
}
d
puts --
proc e s {uplevel 1 $s}
proc f {} {
  e {
    wr
  }
  subst {
    [wr]}
  if 1 {subst {[wr]}}
}
f
subst {
    [wr]}
puts --
proc xa e {
  set x 1
  expr $e
}
xa {[wr] eq ""}
puts --
set e {[wr] eq ""}
expr $e
puts --
expr {[wr] eq ""}
puts --
if $e {}
puts --
proc xb e {
  if $e {}
}
xb $e
puts --
proc xc e {
  if [set e] {}
}
xc $e
puts --
proc xd e {
  while $e {break}
}
xd $e
