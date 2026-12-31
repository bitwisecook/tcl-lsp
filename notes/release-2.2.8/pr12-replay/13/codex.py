import qlib
N='namespace eval a {\n    %s\n    proc f {} {%s}\n}\na::f\nputs [info commands ::h]\n'
G='proc g"x {} {return ok}'
qlib.P.update({'q1':N%('proc {g"x} {} {return ok}','puts [g"x]'),'q2':N%(G,'puts [g"x]'),'q3':N%(G,'g"x'),
'q4':N%('proc g}x {} {return ok}','puts [g}x]'),'q5':N%(G,'puts [{g"x}]'),
'p1':N%('','puts {proc}'),'p2':N%('','puts "proc"'),'p3':N%('','puts {namespace is a word}'),'p4':N%('','puts "info commands"'),'p5':N%('','puts proc'),'p6':N%('','puts {rename it}'),
'g1':N%('proc g {} {return ok}','puts {g}'),'g2':N%('proc g {} {return ok}','puts "g is"')})
