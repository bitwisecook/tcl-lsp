# A compiled command whose body cannot be parsed is logged itself.
proc t s {catch {uplevel #0 $s}; puts "$::errorInfo"; puts --}
proc v s {catch {uplevel #0 $s} m o; puts "$::errorInfo"; puts "[string equal [dict get $o -errorinfo] $::errorInfo] [dict get $o -errorline]"; puts --}
if {[info tclversion] < 8.5} {proc v s {}}
proc q {} {foreach a 1 {append x a; append x "b}}
t q
proc q {} {
  foreach a 1 {
   append x "b}}
t q
proc q {} {foreach a 1 {foreach b 1 {append x a; append x "b}}}
t q
proc q {} {foreach a 1 {if 1 {append x a; append x "b}}}
t q
proc q {} {foreach a 1 {error e; append x "b}}
t q
t {foreach a 1 {append x a; append x "b}}
if {[info tclversion] >= 8.5} {
proc q {} {dict for {k w} {a 1} {append x a; append x "b}}
t q
proc q {} {dict for {k w} {a 1} {append x "b}}
t q
}
if {[info tclversion] >= 8.6} {
proc q {} {lmap a 1 {append x a; append x "b}}
t q
foreach f {{append x a; append x "b} {append x "b} {error e; append x "b}} {
 v "try {$f} finally {}"
 v "try {$f}"
 v "try {$f} on ok {} {}"
 v "try {$f} on error {} {}; error z"
 v "try {error y} on error {} {$f}"
 v "try {error y} on error {} {$f} finally {set u 1}"
 v "try {set y 1} finally {$f}"
 v "try {error y} finally {$f}"
 proc q {} "try {$f} finally {}"
 v q
 proc q {} "\n try {error g} on error {a b} {\n $f} finally {}"
 v q
}
v {try {try {append x "b} finally {}} finally {}}
v {while 1 {try {append x "b} finally {}}}
set b {error e}; v {try $b finally {}}
set b {append x a; append x "b}; v {try $b finally {}}
v {try {error e} finally {}}
}
proc q {} {
  set x 1
  catch {append x a
   append x "b} m; puts $::errorInfo; puts --}
if {[info tclversion] > 8.4} q
if {[info tclversion] < 8.6} exit
proc q {} {
  set x 1
  try {append x a
   append x "b} on ok {} {}}
t q
proc q {} {
  set x 1
  try {append x a
   error c} on error {a b} {
     append x "b}}
t q
