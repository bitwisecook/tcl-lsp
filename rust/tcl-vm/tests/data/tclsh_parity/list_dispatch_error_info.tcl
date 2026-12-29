# A command evaluated from a list is named in errorInfo like any other.
proc q {} {llength}
proc x {} {error a}
proc u s {uplevel 1 $s}
proc two a {
  set b 1
  llength
}
foreach s {{q} {x} {u x} {u {error p}} {error a} {two {a
b}} {eval {error a}} {llength} {nosuch} {foreach a 1 {error b}} {namespace eval foo {error a}}} {
  set l [eval list $s]
  foreach k {{eval $l} {uplevel 0 $l} {uplevel #0 $l} {namespace eval :: $l} {eval {eval $l}}} {
    catch $k
    puts "== $s | $k"
    puts $errorInfo
  }
}
