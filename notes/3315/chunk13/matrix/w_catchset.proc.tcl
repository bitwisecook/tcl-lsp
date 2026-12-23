proc x {} {return RAN}
proc p {} {
set x VAL
set s Q
catch {set s {$x}} e;puts <$e>
puts <$s>
set s Q
catch {set s {[x]}} e;puts <$e>
puts <$s>
set s Q
catch {set s {\n}} e;puts <$e>
puts <$s>
set s Q
catch {set s {a$x [x]\t}} e;puts <$e>
puts <$s>
set s Q
catch {set s \n} e;puts <$e>
puts <$s>
set s Q
catch {set s a\tb} e;puts <$e>
puts <$s>
set s Q
catch {set s "a\n$x"} e;puts <$e>
puts <$s>
set s Q
catch {set s "\$x"} e;puts <$e>
puts <$s>
set s Q
catch {set s \$x} e;puts <$e>
puts <$s>
set s Q
catch {set s \[x\]} e;puts <$e>
puts <$s>
set s Q
catch {set s $x} e;puts <$e>
puts <$s>
set s Q
catch {set s [x]} e;puts <$e>
puts <$s>
set s Q
catch {set s a$x\n} e;puts <$e>
puts <$s>
set s Q
catch {set s { }} e;puts <$e>
puts <$s>
set s Q
catch {set s ""} e;puts <$e>
puts <$s>
set s Q
catch {set s {a\
  b}} e;puts <$e>
puts <$s>
set s Q
catch {set s "{$x}"} e;puts <$e>
puts <$s>
set s Q
catch {set s \{} e;puts <$e>
puts <$s>
set s Q
catch {set s {\{}} e;puts <$e>
puts <$s>
set s Q
catch {set s \u0041} e;puts <$e>
puts <$s>
set s Q
catch {set s {$x(1)}} e;puts <$e>
puts <$s>
set s Q
catch {set s ${x}} e;puts <$e>
puts <$s>
set s Q
catch {set s {${x}}} e;puts <$e>
puts <$s>
set s Q
catch {set s \\} e;puts <$e>
puts <$s>
set s Q
catch {set s {\\}} e;puts <$e>
puts <$s>
}
p

