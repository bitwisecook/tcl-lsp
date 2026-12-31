import json,re,collections
R=[x for x in json.load(open('/tmp/r/rd.json')) if x[1]]+json.load(open('/tmp/r/rd3.json'))
G=collections.defaultdict(list)
def kind(t):
    L=t.split('\n');n=[i for i,x in enumerate(L) if re.search(r'; #\d+$',x)]
    return None
for j,t,w in R:
    if t is None:G['NOT REPRODUCED'].append((j,'',{}));continue
    # the read this entry is about: its number is the position kept by the reducer
    if re.search(r'\[concat|\[linsert',t):k='concat/linsert'
    elif re.search(r'\$x[abd]',t):k='computed $x'
    elif re.search(r'(?m)(catch|if \S+|time|\}|eval|0) \$[sl]\b',t):k='$s'
    else:k='OTHER'
    G[k].append((j,t,w))
print(len(R))
for k,v in G.items():
    print('=====',k,len(v),{a:sum(bool(x[2].get(a)) for x in v) for a in('v227','p9c','p9d')})
    for j,t,w in v:
        if k!='computed $x' or re.search(r'#\d+\n',t):print('  ',j[0]+'-'+j[3]+':'+j[4],j[1],{a for a in w if w[a]},'|',t.replace('\n',' ⏎ ')[:330])
