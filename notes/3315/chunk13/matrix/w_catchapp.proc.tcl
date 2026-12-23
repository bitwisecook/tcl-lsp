proc x {} {return RAN}
proc p {} {
set x VAL
set s Q
puts [catch {append s {$x}} e];puts <$e>
puts <$s>
set s Q
puts [catch {append s {[x]}} e];puts <$e>
puts <$s>
set s Q
puts [catch {append s {\n}} e];puts <$e>
puts <$s>
set s Q
puts [catch {append s {a$x [x]\t}} e];puts <$e>
puts <$s>
set s Q
puts [catch {append s \n} e];puts <$e>
puts <$s>
set s Q
puts [catch {append s a\tb} e];puts <$e>
puts <$s>
set s Q
puts [catch {append s "a\n$x"} e];puts <$e>
puts <$s>
set s Q
puts [catch {append s "\$x"} e];puts <$e>
puts <$s>
set s Q
puts [catch {append s \$x} e];puts <$e>
puts <$s>
set s Q
puts [catch {append s \[x\]} e];puts <$e>
puts <$s>
set s Q
puts [catch {append s $x} e];puts <$e>
puts <$s>
set s Q
puts [catch {append s [x]} e];puts <$e>
puts <$s>
set s Q
puts [catch {append s a$x\n} e];puts <$e>
puts <$s>
set s Q
puts [catch {append s { }} e];puts <$e>
puts <$s>
set s Q
puts [catch {append s ""} e];puts <$e>
puts <$s>
set s Q
puts [catch {append s {a\
  b}} e];puts <$e>
puts <$s>
set s Q
puts [catch {append s "{$x}"} e];puts <$e>
puts <$s>
set s Q
puts [catch {append s \{} e];puts <$e>
puts <$s>
set s Q
puts [catch {append s {\{}} e];puts <$e>
puts <$s>
set s Q
puts [catch {append s \u0041} e];puts <$e>
puts <$s>
set s Q
puts [catch {append s {$x(1)}} e];puts <$e>
puts <$s>
set s Q
puts [catch {append s ${x}} e];puts <$e>
puts <$s>
set s Q
puts [catch {append s {${x}}} e];puts <$e>
puts <$s>
set s Q
puts [catch {append s \\} e];puts <$e>
puts <$s>
set s Q
puts [catch {append s {\\}} e];puts <$e>
puts <$s>
}
p

