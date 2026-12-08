proc build {} { return {puts $secret} }
set rc [catch {eval +[build]} msg]
puts "rc=$rc msg=$msg"
proc build2 {} { return {set y 1} }
set rc [catch {eval [build2]} msg]
puts "control rc=$rc msg=$msg"
