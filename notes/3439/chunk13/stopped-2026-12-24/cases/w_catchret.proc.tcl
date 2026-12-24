proc x {} {return RAN}
proc p {} {
set x VAL
set s Q
puts [catch {return {$x}} e];puts <$e>
puts <$s>
set s Q
puts [catch {return {[x]}} e];puts <$e>
puts <$s>
set s Q
puts [catch {return {\n}} e];puts <$e>
puts <$s>
set s Q
puts [catch {return {a$x [x]\t}} e];puts <$e>
puts <$s>
set s Q
puts [catch {return \n} e];puts <$e>
puts <$s>
set s Q
puts [catch {return a\tb} e];puts <$e>
puts <$s>
set s Q
puts [catch {return "a\n$x"} e];puts <$e>
puts <$s>
set s Q
puts [catch {return "\$x"} e];puts <$e>
puts <$s>
set s Q
puts [catch {return \$x} e];puts <$e>
puts <$s>
set s Q
puts [catch {return \[x\]} e];puts <$e>
puts <$s>
set s Q
puts [catch {return $x} e];puts <$e>
puts <$s>
set s Q
puts [catch {return [x]} e];puts <$e>
puts <$s>
set s Q
puts [catch {return a$x\n} e];puts <$e>
puts <$s>
set s Q
puts [catch {return { }} e];puts <$e>
puts <$s>
set s Q
puts [catch {return ""} e];puts <$e>
puts <$s>
set s Q
puts [catch {return {a\
  b}} e];puts <$e>
puts <$s>
set s Q
puts [catch {return "{$x}"} e];puts <$e>
puts <$s>
set s Q
puts [catch {return \{} e];puts <$e>
puts <$s>
set s Q
puts [catch {return {\{}} e];puts <$e>
puts <$s>
set s Q
puts [catch {return \u0041} e];puts <$e>
puts <$s>
set s Q
puts [catch {return {$x(1)}} e];puts <$e>
puts <$s>
set s Q
puts [catch {return ${x}} e];puts <$e>
puts <$s>
set s Q
puts [catch {return {${x}}} e];puts <$e>
puts <$s>
set s Q
puts [catch {return \\} e];puts <$e>
puts <$s>
set s Q
puts [catch {return {\\}} e];puts <$e>
puts <$s>
}
p

