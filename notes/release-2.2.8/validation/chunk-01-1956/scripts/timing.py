import subprocess,resource,time,sys,os,json,statistics
K='/tmp/claude-0/s/252694261972/scratchpad/keep'
files=sys.argv[2:]; reps=int(sys.argv[1]); out={}
for f in files:
    for b in ('base','fixed'):
        xs=[]
        for i in range(reps):
            r0=resource.getrusage(resource.RUSAGE_CHILDREN); t=time.time()
            try: subprocess.run([f'{K}/{b}-3078/tcl','diag','--dialect','tcl8.6',f],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL,timeout=180); to=False
            except subprocess.TimeoutExpired: to=True
            r1=resource.getrusage(resource.RUSAGE_CHILDREN)
            xs.append((round(r1.ru_utime-r0.ru_utime+r1.ru_stime-r0.ru_stime,2),round(time.time()-t,2),to))
        out[(f,b)]=xs
        print(os.path.basename(f),b,'cpu',[x[0] for x in xs],'wall',[x[1] for x in xs],'timeout',any(x[2] for x in xs),flush=True)
