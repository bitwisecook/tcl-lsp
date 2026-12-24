proc x {} {return RAN}
proc p {} {
set x VAL
proc q {x} {return {$x}}
puts <[q V]>
proc q {x} {return -code ok {$x}}
puts <[q V]>
proc q {x} {return {[x]}}
puts <[q V]>
proc q {x} {return -code ok {[x]}}
puts <[q V]>
proc q {x} {return {\n}}
puts <[q V]>
proc q {x} {return -code ok {\n}}
puts <[q V]>
proc q {x} {return {a$x [x]\t}}
puts <[q V]>
proc q {x} {return -code ok {a$x [x]\t}}
puts <[q V]>
proc q {x} {return \n}
puts <[q V]>
proc q {x} {return -code ok \n}
puts <[q V]>
proc q {x} {return a\tb}
puts <[q V]>
proc q {x} {return -code ok a\tb}
puts <[q V]>
proc q {x} {return "a\n$x"}
puts <[q V]>
proc q {x} {return -code ok "a\n$x"}
puts <[q V]>
proc q {x} {return "\$x"}
puts <[q V]>
proc q {x} {return -code ok "\$x"}
puts <[q V]>
proc q {x} {return \$x}
puts <[q V]>
proc q {x} {return -code ok \$x}
puts <[q V]>
proc q {x} {return \[x\]}
puts <[q V]>
proc q {x} {return -code ok \[x\]}
puts <[q V]>
proc q {x} {return $x}
puts <[q V]>
proc q {x} {return -code ok $x}
puts <[q V]>
proc q {x} {return [x]}
puts <[q V]>
proc q {x} {return -code ok [x]}
puts <[q V]>
proc q {x} {return a$x\n}
puts <[q V]>
proc q {x} {return -code ok a$x\n}
puts <[q V]>
proc q {x} {return { }}
puts <[q V]>
proc q {x} {return -code ok { }}
puts <[q V]>
proc q {x} {return ""}
puts <[q V]>
proc q {x} {return -code ok ""}
puts <[q V]>
proc q {x} {return {a\
  b}}
puts <[q V]>
proc q {x} {return -code ok {a\
  b}}
puts <[q V]>
proc q {x} {return "{$x}"}
puts <[q V]>
proc q {x} {return -code ok "{$x}"}
puts <[q V]>
proc q {x} {return \{}
puts <[q V]>
proc q {x} {return -code ok \{}
puts <[q V]>
proc q {x} {return {\{}}
puts <[q V]>
proc q {x} {return -code ok {\{}}
puts <[q V]>
proc q {x} {return \u0041}
puts <[q V]>
proc q {x} {return -code ok \u0041}
puts <[q V]>
proc q {x} {return {$x(1)}}
puts <[q V]>
proc q {x} {return -code ok {$x(1)}}
puts <[q V]>
proc q {x} {return ${x}}
puts <[q V]>
proc q {x} {return -code ok ${x}}
puts <[q V]>
proc q {x} {return {${x}}}
puts <[q V]>
proc q {x} {return -code ok {${x}}}
puts <[q V]>
proc q {x} {return \\}
puts <[q V]>
proc q {x} {return -code ok \\}
puts <[q V]>
proc q {x} {return {\\}}
puts <[q V]>
proc q {x} {return -code ok {\\}}
puts <[q V]>
}
p

