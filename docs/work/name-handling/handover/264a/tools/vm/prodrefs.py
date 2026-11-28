import sys, re, os
# usage: prodrefs.py ROOT PATTERN MODULE...
root=sys.argv[1]; pat=re.compile(sys.argv[2]); mods=sys.argv[3:]
def is_test_path(p):
    return bool(re.search(r'(^|/)tests?(/|\.rs$)|_tests?\.rs$|/tests_|test_support', p))
def strip_tests(src):
    out=[];i=0;lines=src.split('\n');n=len(lines);k=0
    while k<n:
        l=lines[k]
        if l.strip().startswith('#[cfg(test)]'):
            # skip attribute and the following item
            j=k+1
            while j<n and lines[j].strip().startswith('#['): j+=1
            if j<n and '{' in lines[j]:
                depth=0
                while j<n:
                    depth+=lines[j].count('{')-lines[j].count('}')
                    if depth<=0 and ('}' in lines[j] or '{' in lines[j]): 
                        if depth<=0: break
                    j+=1
            k=j+1; continue
        out.append(l); k+=1
    return '\n'.join(out)
files=[]
for m in mods:
    p=os.path.join(root,m)
    if os.path.isfile(p): files.append(p)
    elif os.path.isdir(p):
        for d,_,fs in os.walk(p):
            for f in fs:
                if f.endswith('.rs'): files.append(os.path.join(d,f))
tot=0; per={}; fcount=0
for f in files:
    rel=os.path.relpath(f,root)
    if is_test_path(rel): continue
    s=strip_tests(open(f).read())
    s='\n'.join(x for x in s.split('\n') if not x.strip().startswith('//'))
    ms=pat.findall(s)
    if ms: fcount+=1
    for x in ms: per[x]=per.get(x,0)+1; tot+=1
print('total',tot,'files',fcount)
for k,v in sorted(per.items(),key=lambda x:-x[1])[:40]: print(v,k)
