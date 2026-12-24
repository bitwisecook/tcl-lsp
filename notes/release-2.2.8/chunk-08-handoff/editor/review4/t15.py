from drv import *
A=S('../srv-rust');B=S('./srvB')
for t in ['if {$x ? $y : $a([string le} {}\n','if {$x?$y:$a([string le} {}\n','if {$x ? $y: $a([string le} {}\n','if {$x ? $y:$a([string le} {}\n','if {$x ? ($y):$a([string le} {}\n','# tcl-dialect: x\n# The caller must proc string first.\nset c [string le abc]\n','puts "rename string {}"\nset c [string le abc]\n','eval "rename \\"string\\" \\"\\""\nset c [string le abc]\n']:
    print(comp(A,t),comp(B,t),repr(t))
A.kill();B.kill()
