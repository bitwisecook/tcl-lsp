# An argument-count error names the command as the script called it: renamed, qualified, aliased, or behind an ensemble (#3259).
proc pp {a b} {}; interp alias {} pa {} pp 1
catch pa m; puts $m
catch {pa} m; puts $m
catch {uplevel #0 pa} m; puts $m
catch {eval {pa}} m; puts $m
proc z {} {catch {pa} m; puts $m; pa}
catch z m; puts $m
interp alias {} al2 {} pa; catch al2 m; puts $m
interp alias {} al4 {} llength; catch al4 m; puts $m
rename file XX; interp alias {} YY {} XX
catch YY m; puts $m; catch XX m; puts $m; catch {YY size} m; puts $m; catch {XX size} m; puts $m
interp alias {} ZZ {} XX size; catch {ZZ} m; puts $m; catch {ZZ 1 2} m; puts $m
rename XX file; interp alias {} YY {} file; catch YY m; puts $m; catch {YY size} m; puts $m; catch {file size} m; puts $m; catch {::file size} m; puts $m
interp alias {} YY {} info; catch YY m; puts $m; catch {YY exists} m; puts $m; catch {::info exists} m; puts $m
interp alias {} QQ {} string; catch QQ m; puts $m; catch {QQ length} m; puts $m
interp alias {} sr {} string range abc; catch sr m; puts $m;interp alias {} sr {} info exists; catch sr m; puts $m;interp alias {} sr {} string range; catch sr m; puts $m; proc c {} {interp alias {} sr {} string range abc; catch {if} m; puts $m; catch {::if 1} m; puts $m;catch {::if 1 then} m; puts $m;catch {::if 0 a else} m; puts $m; catch {::if 0 a elseif} m; puts $m;catch {::if 0 a b c} m; puts $m; set x ::if; catch {$x 0 a elseif} m; puts $m;catch {$x 0 a b c} m; puts $m};c; rename if XX; catch {XX 1} m; puts $m; interp alias {} YY {} XX; catch {YY 1} m; puts $m;catch {YY} m; puts $m
