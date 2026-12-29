# Where `info frame` places the scripts of control commands, `catch`, `try`
# and `subst`, compiled with the command or run by it. From a file: lines within an `eval` read from
# standard input are not all as C counts them.
if {[catch {info frame}]} {puts skipped; exit}
if {[info script] eq {}} {puts skipped; exit}
proc wr {} {set n [info frame]; for {set i 1} {$i<=$n} {incr i} {set d [info frame $i]; catch {dict set d file [file tail [dict get $d file]]}; puts "$i $d"}; return 1}
set e {1}
if $e {
  wr
}
if $e {wr} else {wr}
while $e {
  wr; break
}
for {} $e {} {
  wr; break}
set b {wr}
foreach x 1 $b
catch $b
switch -exact -- a {b {} a
 {
  wr}}
switch -glob a b {} a {
 wr
}
switch a "a wr"
catch {
  wr
  error x} m
foreach x {1 2} {
  wr
}
proc q {} {
  foreach x 1 {
    wr
  }
  catch {
    wr
  }
  switch a {
   a {
     wr}
  }
  set y [subst {a
   [wr] b
   [wr]}]
  subst -novariables {
   [wr]}
  set t {
  [wr]}
  subst $t
  eval {
   subst {
     [wr]}
   expr $::e+[wr]
  }
}
q
set t "\[wr\]"
subst $t
eval {
  foreach a 1 {
   wr}
  catch {
   wr}
}
dict for {a b} {1 2} {
  wr
}
if {[package vcompare [info patchlevel] 8.6] >= 0} {
lmap x 1 {
  wr
}
dict map {a b} {1 2} {
  wr
}
try {
  wr
} finally {
  wr
}
}
