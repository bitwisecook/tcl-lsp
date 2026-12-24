proc x {} {return RAN}
proc p {} {
set x VAL
set s Q
catch {lappend s {$x}} e;puts <$e>
puts <$s>
set s Q
catch {lappend s {[x]}} e;puts <$e>
puts <$s>
set s Q
catch {lappend s {\n}} e;puts <$e>
puts <$s>
set s Q
catch {lappend s {a$x [x]\t}} e;puts <$e>
puts <$s>
set s Q
catch {lappend s \n} e;puts <$e>
puts <$s>
set s Q
catch {lappend s a\tb} e;puts <$e>
puts <$s>
set s Q
catch {lappend s "a\n$x"} e;puts <$e>
puts <$s>
set s Q
catch {lappend s "\$x"} e;puts <$e>
puts <$s>
set s Q
catch {lappend s \$x} e;puts <$e>
puts <$s>
set s Q
catch {lappend s \[x\]} e;puts <$e>
puts <$s>
set s Q
catch {lappend s $x} e;puts <$e>
puts <$s>
set s Q
catch {lappend s [x]} e;puts <$e>
puts <$s>
set s Q
catch {lappend s a$x\n} e;puts <$e>
puts <$s>
set s Q
catch {lappend s { }} e;puts <$e>
puts <$s>
set s Q
catch {lappend s ""} e;puts <$e>
puts <$s>
set s Q
catch {lappend s {a\
  b}} e;puts <$e>
puts <$s>
set s Q
catch {lappend s "{$x}"} e;puts <$e>
puts <$s>
set s Q
catch {lappend s \{} e;puts <$e>
puts <$s>
set s Q
catch {lappend s {\{}} e;puts <$e>
puts <$s>
set s Q
catch {lappend s \u0041} e;puts <$e>
puts <$s>
set s Q
catch {lappend s {$x(1)}} e;puts <$e>
puts <$s>
set s Q
catch {lappend s ${x}} e;puts <$e>
puts <$s>
set s Q
catch {lappend s {${x}}} e;puts <$e>
puts <$s>
set s Q
catch {lappend s \\} e;puts <$e>
puts <$s>
set s Q
catch {lappend s {\\}} e;puts <$e>
puts <$s>
}
p

