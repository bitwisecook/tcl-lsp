# The line a command in a condition or an `expr` operand is on, in `errorInfo`
# and in `info frame`, and the `info frame` level an expression adds where the
# release runs its command instead of compiling it.
proc foo {} {error x}
proc t {n} {catch {uplevel #0 $n} m; puts "$n: $m\n$::errorInfo\n--"}
proc a {} {
  set z 1
  if {[foo]} {
  }
}
proc b {} {
  set z 1
  while {$z &&
     [foo]} {
  }
}
proc c {} {

  if {$::z eq 1} {
  } elseif {[foo]} {
  }
}
proc d {} {


  set x [expr {
    [foo]}]
}
proc e {} {


  expr {1 + [catch {foo}] +
    [foo]}
}
proc f {} {

  for {set i 0} {[foo]} {} {}
}
proc g {} {


  return [expr {[foo]}]
}
proc h {} {


  if {[string length [foo]]} {}
}
proc i {} {

  if {"a
   [foo]"} {}
}
proc one {} {return 1}
proc j {} {

  while {[one]} {

    foo
  }
}
proc k {} {

  while {
    [foo]} {}
}
proc l {} {

  for {
    foo} {[one]} {} {}
}
proc m {} {

  for {} {[one]} {
    set a [foo]} {}
}
proc n {} {

  for {} {[one]} {} {
    if {1} {
      foo
    }
  }
}
proc o {} {
  while {[one]} {
    while {[one]} {
      foo
    }
  }
}
set z 2
foreach n {a b c d e f g h i j k l m n o} {t $n}
t {

if {[foo]} {}}
t {if {1} {


 if {[foo]} {}}}
proc all {w} {
  if {[catch {info frame} n]} {puts "== $w"; return 1}
  puts "== $w $n"
  for {set i 1} {$i < $n} {incr i} {
    set f [info frame $i]
    set o {}
    foreach k {type line cmd proc lambda level} {
      if {[dict exists $f $k]} {append o " $k={[dict get $f $k]}"}
    }
    puts "  $i$o"
  }
  return 1
}
if {[all a]} {}
while {[all d] > 1} {}
for {} {[all e] > 1} {} {}
expr {[all f]}
expr [all g]
if [all i] {}
if {[all k] && [all k2]} {}
if {0} {} elseif {[all l]} {}
if 1 {if {[all n]} {}}
eval {if {[all p]} {}}
set b {if {[all q]} {}}
eval $b
namespace eval Z {if {[all r]} {}}
while 1 {if {[all s]} break}
if {
  [all v]
} {
  all w
}
if {0} {
} elseif {
  [all v2]} {
}
proc pp {} {
  if {[all x]} {}
  expr {[all y]}
  set q x[all z]
}
pp
if {[pp] == 2} {}
