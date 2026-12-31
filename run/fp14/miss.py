# Programs that fail in tclsh: each must keep its report
import subprocess,sys,re
T={'c.w159':('oo::class create C {method m {} {next}}\n# objdefine and filter\n[C new] m\n','W159'),
's.w159':('oo::class create C {method m {} {next}}\nputs "objdefine filter"\n[C new] m\n','W159'),
'w160.m':('oo::class create A {}\noo::class create B {method q {} {A destroy}}\noo::class create A {}\n','W160'),
'w160.o':('oo::class create A {}\noo::class create B {method q {} {}}\noo::class create A {}\n','W160'),
'l1':('oo::class create C {method k {} {}}\noo::objdefine C method f {} {}\n[C new] f\n','W308'),'l1f':('oo::class create C {method k {} {}}\noo::objdefine C forward f list 1\n[C new] f\n','W308'),
'l2':('oo::class create X {method f {} {}}\noo::class create C {method k {} {}}\noo::objdefine C mixin X\n[C new] nope\n','W308'),'l2f':('oo::class create X {method f {} {}}\noo::class create C {method k {} {}}\noo::objdefine C mixin X\n[C new] f\n','W308'),
'l3':('oo::class create X {method f {} {}}\noo::class create C {constructor {} {oo::objdefine [self] mixin X}\nmethod k {} {}}\n[C new] nope\n','W308'),'l1v':('oo::class create C {method k {} {}}\noo::objdefine C method f {} {}\nset o [C new]\n$o f\n','W308'),
'w161.b':('proc p {} {}\noo::class create B {method q {} {rename ::p {}}}\ninfo class methods p\n','W161')}
for k,(t,w) in T.items():
    open('/tmp/steward-miss.tcl','w').write(t);e=subprocess.run(['tclsh9.0','/tmp/steward-miss.tcl'],capture_output=True,text=True).returncode
    print(k,'fails' if e else 'RUNS',{b:w in subprocess.run([f'tcl-{b}','diag','--dialect','tcl9.0','/tmp/steward-miss.tcl'],capture_output=True,text=True).stdout for b in sys.argv[1:]})
