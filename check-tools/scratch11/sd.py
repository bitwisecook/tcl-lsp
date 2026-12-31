import subprocess,glob,re
for V,s in(('8.6','00540'),('8.6','00840'),('8.4','00480'),('8.5','00060'),('8.5','01440'),('9.1','01260')):
    F=sorted(f for f in glob.glob(f'/tmp/steward/run/wparen/t/{V}.*.tcl') if re.search(r'/\d\.\d\.\d+\.tcl$',f))
    i=[k for k,f in enumerate(F) if s in f][0]
    for f in F[i:i+60]:
        o=[subprocess.run(['/home/user/bin/tcl-'+b,'opt','--dialect','tcl'+V,f],capture_output=True,text=True).stdout for b in('p5h','p6')]
        if o[0]!=o[1]:
            print('##',f)
            S=open(f).read().split('\n')
            a,b=o[0].split('\n'),o[1].split('\n')
            import difflib
            print('\n'.join(l for l in difflib.unified_diff(a,b,lineterm='',n=2))[:900])
