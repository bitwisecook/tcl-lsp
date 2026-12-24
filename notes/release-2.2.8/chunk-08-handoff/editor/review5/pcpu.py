import re,resource,subprocess,sys
src=open('perf.py').read(); exec(src[:src.index('for n,s in P.items():')])
M='/tmp/claude-0/s/409314351984/scratchpad/m/'
def cpu(b,*a):
    r0=resource.getrusage(resource.RUSAGE_CHILDREN); rc=subprocess.run([M+b,*a],capture_output=True).returncode; r=resource.getrusage(resource.RUSAGE_CHILDREN)
    return round(r.ru_utime-r0.ru_utime+r.ru_stime-r0.ru_stime,1),rc
P['dict300']="".join(f"proc d{i} {{d}} {{dict with d {{incr ::g{i}; d{(i+1)%300} $d}}; set r [if 1 {{set x {i}}}]; foreach k $d {{lappend o [catch {{incr ::h{i}}} m]}}}}\n" for i in range(300))
for n in ('mixed300','cb600','lam200','nest64','nest200','dbl9','corocoro','longprefix','dict300'):
    f='p_'+n+'.tcl'; open(f,'w').write(P[n]); print(n,'base',cpu('tcl-base','opt','--profile','full','--dialect','tcl8.6',f),'new5',cpu(sys.argv[1],'opt','--profile','full','--dialect','tcl8.6',f),flush=True)
