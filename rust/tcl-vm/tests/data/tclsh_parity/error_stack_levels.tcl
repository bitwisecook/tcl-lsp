# The -errorstack of errors caught at several levels and in coroutines.
if {![package vsatisfies [info patchlevel] 8.6-]} {puts skipped; exit}
proc k {} {error x}
proc t b {
  catch k m o
  puts [lrange [dict get $o -errorstack] 2 end]
  eval {catch k m o}
  puts [lrange [dict get $o -errorstack] 2 end]
  eval [list catch k m o]
  puts [lrange [dict get $o -errorstack] 2 end]
  k
}
catch {t 1} m o
puts [lrange [dict get $o -errorstack] 2 end]
catch {coroutine c k} m o
puts [lrange [dict get $o -errorstack] 2 end]
catch {coroutine c error y} m o
puts [dict get $o -errorstack]
proc u {} {uplevel 1 {error x}}
catch {u} m o
puts [lrange [dict get $o -errorstack] 2 end]
