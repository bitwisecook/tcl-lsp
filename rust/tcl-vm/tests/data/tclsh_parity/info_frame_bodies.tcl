# `info frame` for the bodies that commands run.
# A script read from standard input has no file to place its commands in.
if {[info script] eq "" || [catch {info frame}]} {
    puts skipped
    exit
}
proc wr {} {set d [info frame 2]; catch {dict set d file x}; puts $d}
proc w0 {} {set d [info frame -1]; catch {dict set d file x}; puts $d}

catch {wr}
if 1 {wr}
while 1 {wr; break}
foreach a 1 {wr}
catch {set b 1
 wr}
eval {wr}
wr
catch {w0}
if 1 {
  w0}
catch {wr}
foreach a 1 {wr}
for {set i 0} {$i<1} {incr i} {wr}
switch a {a {wr}}
time {wr} 1
namespace eval x {wr}
uplevel #0 {wr}
proc q {} {
  catch {wr}
  uplevel 1 {wr}
}
q
set n [catch {wr}]
catch {
  wr} m
catch {wr} m o
catch {error x; wr}
