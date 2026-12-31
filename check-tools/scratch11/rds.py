import json,re,collections
R=json.load(open('/tmp/r/rd.json'));G=collections.defaultdict(list)
for j,t,w in R:
    if t is None:G['not reproduced'].append((j,'',{}));continue
    b='\n'.join(x for x in t.split('\n') if not re.match(r'proc (?!go)|namespace eval nn|set c \[lindex|foreach x_|go \$c|global xa|^}$|proc go|set k 0',x));G[re.sub(r'\b[abdq]\b','V',re.sub(r'R\d+|#\d+','',b))].append((j,b,w))
for k,v in sorted(G.items(),key=lambda x:-len(x[1])):print(len(v),{a:sum(x[2].get(a,0) for x in v) for a in('v227','p9c','p9d')},v[0][0][0]+'-'+v[0][0][3]+':'+v[0][0][4],'|',v[0][1].replace('\n',' ⏎ ')[:260])
