# Programs that fail in tclsh: each must keep its report
import subprocess,sys,re
T={'c.w159':('oo::class create C {method m {} {next}}\n# objdefine and filter\n[C new] m\n','W159'),
's.w159':('oo::class create C {method m {} {next}}\nputs "objdefine filter"\n[C new] m\n','W159'),
'w160.m':('oo::class create A {}\noo::class create B {method q {} {A destroy}}\noo::class create A {}\n','W160'),
'w160.o':('oo::class create A {}\noo::class create B {method q {} {}}\noo::class create A {}\n','W160'),
'w161.b':('proc p {} {}\noo::class create B {method q {} {rename ::p {}}}\ninfo class methods p\n','W161')}
for k,(t,w) in T.items():
    open('/tmp/steward-miss.tcl','w').write(t);e=subprocess.run(['tclsh9.0','/tmp/steward-miss.tcl'],capture_output=True,text=True).returncode
    print(k,'fails' if e else 'RUNS',{b:w in subprocess.run([f'tcl-{b}','diag','--dialect','tcl9.0','/tmp/steward-miss.tcl'],capture_output=True,text=True).stdout for b in sys.argv[1:]})
