import subprocess,resource,time,sys,os
K='/tmp/claude-0/s/252694261972/scratchpad/keep'
f=sys.argv[1]; d=sys.argv[2]
for b in ('base','fixed'):
    r0=resource.getrusage(resource.RUSAGE_CHILDREN); t=time.time()
    try: subprocess.run([f'{K}/{b}-3078/tcl','diag','--dialect',d,f],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL,timeout=900); to=False
    except subprocess.TimeoutExpired: to=True
    r1=resource.getrusage(resource.RUSAGE_CHILDREN)
    print(os.path.basename(f),d,b,'cpu %.1fs wall %.1fs timeout=%s'%(r1.ru_utime+r1.ru_stime-r0.ru_utime-r0.ru_stime,time.time()-t,to),flush=True)
