import sys,subprocess,difflib,glob
n=0
for f in sorted(glob.glob('/tmp/r/k31/p.*.tcl')):
    o=[subprocess.run([f'/home/user/bin/tcl-{b}','opt','--dialect','tcl8.6',f],capture_output=True,text=True).stdout for b in('p9d','p9c')]
    if o[0]!=o[1]:
        n+=1
        if n>7:break
        print('##',f[-10:]);print(open(f).read().split('proc go')[-1][:420]);print('\n'.join(l for l in difflib.unified_diff(o[1].split('\n'),o[0].split('\n'),lineterm='',n=0) if l[0] in '+-' and '#' not in l[:3]))
