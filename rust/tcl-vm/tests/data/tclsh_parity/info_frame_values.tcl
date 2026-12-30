# `info frame` for scripts that come from variables.
# A script read from standard input has no file to place its commands in.
if {[info script] eq "" || [catch {info frame}]} {
    puts skipped
    exit
}
proc wr {{l 2}} {set d [info frame $l]; catch {dict set d file x}; puts "[info frame] $d"}
set dd {a 1}
dict for {k v} $dd {wr}
dict with dd {wr}
dict update dd a A {wr}
set b {wr}
catch $b
foreach a 1 $b
foreach a 1 {
  set x 1
  wr
}
proc run {body} {foreach x 1 $body; uplevel 1 $body; eval $body}
run {wr}
run {wr 3}
run {
 wr}
proc r2 {} {
  set b {wr}
  foreach a 1 $b
  foreach a {1} {
    wr
  }
}
r2
