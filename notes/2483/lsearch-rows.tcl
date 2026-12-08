foreach v {1e-320 1e400} {
foreach s {{-exact -real [list $v 1] 1} {-exact -real [list 1 $v] 1} {-exact -real [list 1 2] $v} {-sorted -real [list 1 2] $v} {-real -all -exact [list 5 $v] 2} {-not -exact -real [list 1 $v] 1} {-inline -exact -real [list $v] 1}} {
  set ::errorCode NONE; set rc [catch "lsearch $s" r]; puts "$v $s -> $rc <$r> $::errorCode"
}}
