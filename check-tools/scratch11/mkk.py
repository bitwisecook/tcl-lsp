import re,os,subprocess,sys,glob
O='/home/user/out/check-3e970004/';c={}
for f in glob.glob(O+'gen*-ren-*.txt'):
    m,s=re.match(r'.*/(gen2?)-ren-(\d+)',f).groups();e=dict(os.environ,SEED=s,N='60')
    if m=='gen':e['EV']='1'
    for l in open(f):
        if l.startswith('BREAK'):
            _,k,w,_,at=l.split()[:5];fn,ln,col=at.split(':')
            o=subprocess.run(['python3','dump.py',m,k],env=e,capture_output=True,text=True,cwd='/mnt/project-files/release-2.2.8/wways').stdout
            t=o[o.index('--- '+fn):] ;x=re.search(rf'(?m)^ *{ln} (.*)$',t)[1][:int(col)-1].strip();q=(w[:2],x);c[q]=c.get(q,0)+1
print(c)
