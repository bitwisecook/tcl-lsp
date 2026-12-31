# for each break: the output lines that changed, with the program line that printed them
import sys,os,subprocess,re
for l in open(sys.argv[2]):
    f,n,w,at=l.split()
    seed={'r81':801,'r82':802,'r83':803,'r91':901,'r92':902,'r93':903,'ns':812}.get(f);N=100 if f=='ns' else 120 if f[1]=='8' else 80;v='8.6' if f[1]!='9' else '9.0'
    p=at.split(':');e=dict(os.environ,SEED=str(seed),N=str(N))
    o=subprocess.run(['python3','show.py',sys.argv[1],v,n,w,':'.join([p[0],p[1],p[2]]),'zfresh','x'],capture_output=True,text=True,env=dict(e,KIND='ns,var') if f=='ns' else e,errors='replace').stdout
    a,_,b=o.partition('OUTPUT');d=[x for x in b.split('\n') if x[:1] in '+-' and x[:3] not in('---','+++')][:4];q=[x for x in b.split('\n') if re.match(r' *\d+ ',x) and 'catch {' in x and re.search(rf'\b{w}\b|\$k|\$v|\$n|\$c',x)]
    print('##',f,n,w,at,'|',' | '.join(x[:90] for x in d),'|| edits:',' ; '.join(x[:70] for x in a.split('\n') if x[:1]=='+' and x[:3]!='+++')[:200])
