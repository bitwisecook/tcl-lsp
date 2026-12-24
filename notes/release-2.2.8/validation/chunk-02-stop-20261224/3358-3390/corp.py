import os,re,subprocess,m
root='../wt3358';L=[];seen=set()
fs=subprocess.run(['git','-C',root,'ls-files'],capture_output=True,text=True).stdout.split('\n')
rx=re.compile(r'(?m)^\s*when\s+[A-Z][A-Z0-9_]+\b')
def add(k,t):
    if rx.search(t) and t not in seen: seen.add(t);L.append(((k,'','x',0),t+'\n'))
def rules(t):
    for x in re.finditer(r'(?m)^\s*(?:ltm |gtm )?rule\s+\S+\s*\{',t):
        i=x.end();d=1;j=i
        while j<len(t) and d:
            if t[j]=='\\': j+=2;continue
            d+=(t[j]=='{')-(t[j]=='}');j+=1
        yield t[i:j-1]
for f in fs:
    p=f'{root}/{f}'
    if not os.path.isfile(p) or os.path.getsize(p)>3e6: continue
    try:t=open(p).read()
    except Exception: continue
    if re.search(r'\.irules?$|\.irul$|\.tcl$',f): add(f,t)
    elif re.search(r'\.(conf|scf)$',f):
        for b in rules(t): add(f,b)
    elif f.endswith('.md'):
        for b in re.findall(r'(?ms)^```\w*\n(.*?)^```',t): add(f,b)
    elif f.endswith('.rs'):
        for b in re.findall(r'(?s)r(?:#+)?"(.*?)"#*',t): add(f,b)
        for b in re.findall(r'(?s)(?<!r)(?<!#)"((?:[^"\\]|\\.)*)"',t):
            if 'when ' in b and '{}' not in b: 
                b=re.sub(r'\\\n\s*','',b).replace('\\n','\n').replace('\\t','\t').replace('\\"','"').replace('\\\\','\\'); add(f,b)
L.sort(key=lambda x:x[0][0].endswith('.rs'));print(len(L),len([1 for k,_ in L if not k[0].endswith('.rs')]))
if __name__=='__main__': m.PROC='';m.run(L,'corp','corp')
