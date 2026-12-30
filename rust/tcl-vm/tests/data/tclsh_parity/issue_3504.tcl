# #3504: TclVM: `-errorline`, the procedure line of a stray `break`, and the order of the return options differ from Tcl
proc outside {} {
  set x 1
  break
}
catch outside m o
puts [string map {\n /} [dict get $o -errorinfo]]|[dict get $o -errorline]
proc outc {} {


  if {1} {
    continue
  }
}
catch outc m o
puts [string map {\n /} [dict get $o -errorinfo]]|[dict get $o -errorline]
proc retb {} {
  set x 1
  return -code break
}
proc callb {} {
  set z 1
  retb
}
catch callb m o
puts [string map {\n /} [dict get $o -errorinfo]]|[dict get $o -errorline]
proc err {} {
  set z 1
  error x
}
catch err m o
puts [string map {\n /} [dict get $o -errorinfo]]|[dict get $o -errorline]
proc evb {} {
  set z 1
  eval {
     break }
}
catch evb m o
puts [string map {\n /} [dict get $o -errorinfo]]|[dict get $o -errorline]
proc dynb b {
  set z 1
  $b
}
catch {dynb break} m o
puts [string map {\n /} [dict get $o -errorinfo]]|[dict get $o -errorline]
catch {apply {{} {
  set z 1
  break}}} m o
puts [string map {\n /} [dict get $o -errorinfo]]|[dict get $o -errorline]
proc nest {} {
  set y 1
  outside
}
catch nest m o
puts [string map {\n /} [dict get $o -errorinfo]]|[dict get $o -errorline]
proc q {} {
  set x 1

  catch {error a}
  break
}
catch q m o
puts [string map {\n /} [dict get $o -errorinfo]]|[dict get $o -errorline]
proc q2 {} {
  set x 1

  catch {
     set y 1

     error a}
  break
}
catch q2 m o
puts [string map {\n /} [dict get $o -errorinfo]]|[dict get $o -errorline]
proc caught {} {
  set x 1
  catch {nosuch} m o
  dict get $o -errorline
}
proc outside {} {
  set x 1
  break
}
puts [caught]
catch outside m o
puts [string map {\n /} [dict get $o -errorinfo]]
puts [lsearch -all -inline -glob $o -*]
catch {error a b {c d}} m o
puts [lsearch -all -inline -glob $o -*]
proc options {} {return -options {-code 3 -level 0 -k v} z}
catch options m o
puts [dict exists $o -k]
