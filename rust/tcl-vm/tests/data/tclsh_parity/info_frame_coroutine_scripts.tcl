# A coroutine that yields inside a script keeps its own state: the scripts
# outside it keep their lines, and so do its own when it goes on.
if {[package vcompare [package present Tcl] 8.6] < 0} {puts "no TclOO or coroutines"; exit}
proc run {b} {uplevel 1 $b}
proc show {t} {puts "$t [dict remove [p] file cmd]"; proc p {} {info frame 0}}
proc gen {} {
  run {
   yield
   proc p {} {info frame 0; #a
   }
   show inner
   yield
  }
  eval {
   yield
   proc p {} {info frame 0; #b
   }
   show inner2
  }
}
coroutine c gen
run {proc p {} {info frame 0; #c
}}
show outer
c
run {proc p {} {info frame 0; #d
}}
show outer2
c
c
run {proc p {} {info frame 0; #e
}}
show outer3
