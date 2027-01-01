# `info frame` for the scripts of `try`, `lmap` and `dict`.
# A script read from standard input has no file to place its commands in.
if {[info script] eq "" || [info commands ::try] eq ""} {
    puts skipped
    exit
}
proc wr {{l 2}} {set d [info frame $l]; catch {dict set d file x}; puts "[info frame] $d"}
try {wr} finally {wr}
try {
 error x} on error {} {
  wr}
lmap a 1 {wr}
dict map {a b} {1 2} {wr}
dict filter {a 1} script {k v} {wr; expr 1}
