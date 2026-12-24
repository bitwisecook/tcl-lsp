proc x {} {return RAN}
proc p {} {
set x VAL
set s Q
puts [catch {error {$x}} e];puts <$e>
puts <$s>
set s Q
puts [catch {error {[x]}} e];puts <$e>
puts <$s>
set s Q
puts [catch {error {\n}} e];puts <$e>
puts <$s>
set s Q
puts [catch {error {a$x [x]\t}} e];puts <$e>
puts <$s>
set s Q
puts [catch {error \n} e];puts <$e>
puts <$s>
set s Q
puts [catch {error a\tb} e];puts <$e>
puts <$s>
set s Q
puts [catch {error "a\n$x"} e];puts <$e>
puts <$s>
set s Q
puts [catch {error "\$x"} e];puts <$e>
puts <$s>
set s Q
puts [catch {error \$x} e];puts <$e>
puts <$s>
set s Q
puts [catch {error \[x\]} e];puts <$e>
puts <$s>
set s Q
puts [catch {error $x} e];puts <$e>
puts <$s>
set s Q
puts [catch {error [x]} e];puts <$e>
puts <$s>
set s Q
puts [catch {error a$x\n} e];puts <$e>
puts <$s>
set s Q
puts [catch {error { }} e];puts <$e>
puts <$s>
set s Q
puts [catch {error ""} e];puts <$e>
puts <$s>
set s Q
puts [catch {error {a\
  b}} e];puts <$e>
puts <$s>
set s Q
puts [catch {error "{$x}"} e];puts <$e>
puts <$s>
set s Q
puts [catch {error \{} e];puts <$e>
puts <$s>
set s Q
puts [catch {error {\{}} e];puts <$e>
puts <$s>
set s Q
puts [catch {error \u0041} e];puts <$e>
puts <$s>
set s Q
puts [catch {error {$x(1)}} e];puts <$e>
puts <$s>
set s Q
puts [catch {error ${x}} e];puts <$e>
puts <$s>
set s Q
puts [catch {error {${x}}} e];puts <$e>
puts <$s>
set s Q
puts [catch {error \\} e];puts <$e>
puts <$s>
set s Q
puts [catch {error {\\}} e];puts <$e>
puts <$s>
}
p

